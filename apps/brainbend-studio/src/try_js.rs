//! The JavaScript of a lesson's "Run JavaScript" actions, run while trying a lesson in the editor.
//!
//! The published player runs a script as `new Function(code)()` in the browser. Here there is no page, so a script runs in a small engine (Boa)
//! that has what Storyline-style scripts use: `GetPlayer().GetVar(name)` and `SetVar(name, value)`, `console`, and `window`. A script that
//! reaches for the page (`document`, `alert`, `localStorage`) fails with the engine's message, which the editor shows, and Preview runs it for
//! real. A script cannot loop forever: the engine stops it after a few million turns of a loop.
use boa_engine::{Context, Source};
use brainbend_doc::run::ScriptOutcome;
use brainbend_doc::Value;

/// The most turns of loops, and levels of calls, a script gets.
const LOOP_LIMIT: u64 = 5_000_000;
const RECURSION_LIMIT: usize = 400;

/// Runs `code` with the variables as they are now, and says what it set and printed, or how it failed.
pub fn run(code: &str, vars: &[(String, Value)]) -> ScriptOutcome {
    let to_json = |v: &Value| match v { Value::Bool(b) => serde_json::json!(b), Value::Num(n) => serde_json::json!(n), Value::Text(t) => serde_json::json!(t) };
    let vars_json: serde_json::Map<String, serde_json::Value> = vars.iter().map(|(n, v)| (n.clone(), to_json(v))).collect();
    // What the script is given, and the player's own object: GetPlayer().GetVar / SetVar over a copy of the variables, with every SetVar noted.
    let setup = format!(
        "var __vars = {}; var __sets = []; var __log = []; var __err = null;\n\
         var window = globalThis, self = globalThis;\n\
         var console = {{}};\n\
         ['log', 'info', 'warn', 'error', 'debug'].forEach(function (k) {{ console[k] = function () {{ __log.push(Array.prototype.map.call(arguments, function (a) {{ try {{ return typeof a === 'object' ? JSON.stringify(a) : String(a); }} catch (e) {{ return String(a); }} }}).join(' ')); }}; }});\n\
         function GetPlayer() {{ return {{\n\
           GetVar: function (n) {{ return __vars[n]; }},\n\
           SetVar: function (n, v) {{ if (Object.prototype.hasOwnProperty.call(__vars, n)) {{ __vars[n] = v; __sets.push([n, v]); }} }}\n\
         }}; }}\n",
        serde_json::Value::Object(vars_json));
    let call = format!("try {{ (new Function({}))(); }} catch (e) {{ __err = String(e && e.stack ? e : e); }}\n", serde_json::to_string(code).unwrap_or_else(|_| "\"\"".into()));
    let result = "JSON.stringify({ sets: __sets, log: __log, err: __err })";

    let mut ctx = Context::default();
    ctx.runtime_limits_mut().set_loop_iteration_limit(LOOP_LIMIT);
    ctx.runtime_limits_mut().set_recursion_limit(RECURSION_LIMIT);
    if let Err(e) = ctx.eval(Source::from_bytes(&setup)).and_then(|_| ctx.eval(Source::from_bytes(&call))) {
        // A limit (a loop that never ends) is not something the script can catch.
        return ScriptOutcome { error: Some(clean(&e.to_string(), true)), ..Default::default() };
    }
    let text = match ctx.eval(Source::from_bytes(result)).and_then(|v| v.to_string(&mut ctx)) {
        Ok(t) => t.to_std_string_escaped(),
        Err(e) => return ScriptOutcome { error: Some(clean(&e.to_string(), false)), ..Default::default() },
    };
    let Ok(done) = serde_json::from_str::<serde_json::Value>(&text) else { return ScriptOutcome { error: Some("The script's result could not be read.".into()), ..Default::default() } };
    let sets = done["sets"].as_array().map(|a| a.iter().filter_map(|pair| {
        let name = pair.get(0)?.as_str()?.to_string();
        let value = match pair.get(1)? {
            serde_json::Value::Bool(b) => Value::Bool(*b),
            serde_json::Value::Number(n) => Value::Num(n.as_f64()?),
            serde_json::Value::String(t) => Value::Text(t.clone()),
            other => Value::Text(other.to_string()),
        };
        Some((name, value))
    }).collect()).unwrap_or_default();
    let log = done["log"].as_array().map(|a| a.iter().filter_map(|l| l.as_str().map(String::from)).collect()).unwrap_or_default();
    let error = done["err"].as_str().map(|e| clean(e, false));
    ScriptOutcome { sets, log, error }
}

/// The engine's message for the author: short, and a hint when it is the page a script reached for.
fn clean(msg: &str, limit: bool) -> String {
    let first = msg.lines().next().unwrap_or(msg).trim().to_string();
    if limit || first.to_lowercase().contains("loop") && first.to_lowercase().contains("limit") { return "The script ran for too long (a loop that does not end?), so it was stopped.".into(); }
    for page in ["document", "alert", "localStorage", "sessionStorage", "navigator", "location", "fetch", "XMLHttpRequest", "prompt", "confirm"] {
        if first.contains(&format!("{page} is not defined")) || first.contains(&format!("{page}' is not defined")) {
            return format!("{first} (scripts that use the page, such as {page}, only run in Preview)");
        }
    }
    first
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars() -> Vec<(String, Value)> { vec![("Score".into(), Value::Num(3.0)), ("Name".into(), Value::Text("Ann".into())), ("Done".into(), Value::Bool(false))] }

    #[test]
    fn a_script_reads_and_sets_variables_through_getplayer_and_prints() {
        let out = run("var p = GetPlayer(); var s = p.GetVar('Score'); p.SetVar('Score', s + 10); p.SetVar('Name', p.GetVar('Name') + '!'); p.SetVar('Done', true); console.log('score was', s); console.log({a: 1});", &vars());
        assert_eq!(out.error, None);
        assert_eq!(out.sets, [("Score".to_string(), Value::Num(13.0)), ("Name".to_string(), Value::Text("Ann!".into())), ("Done".to_string(), Value::Bool(true))]);
        assert_eq!(out.log, ["score was 3", "{\"a\":1}"]);
    }

    #[test]
    fn a_later_getvar_in_the_same_script_sees_an_earlier_setvar_and_unknown_names_are_ignored() {
        let out = run("var p = GetPlayer(); p.SetVar('Score', 1); p.SetVar('Score', p.GetVar('Score') + 1); p.SetVar('Nope', 5); console.log(String(p.GetVar('Nope')));", &vars());
        assert_eq!(out.sets, [("Score".to_string(), Value::Num(1.0)), ("Score".to_string(), Value::Num(2.0))]);
        assert_eq!(out.log, ["undefined"]);
    }

    #[test]
    fn a_script_that_throws_or_is_not_valid_reports_the_engines_message() {
        let out = run("var x = ;", &vars());
        assert!(out.error.as_deref().is_some_and(|e| e.contains("SyntaxError")), "{:?}", out.error);
        let out = run("GetPlayer().SetVar('Score', 9); throw new Error('nope');", &vars());
        assert!(out.error.as_deref().is_some_and(|e| e.contains("nope")), "{:?}", out.error);
        assert_eq!(out.sets, [("Score".to_string(), Value::Num(9.0))], "what it set before it failed still stands");
    }

    #[test]
    fn a_script_that_uses_the_page_says_it_needs_preview() {
        let out = run("document.getElementById('x').click();", &vars());
        let e = out.error.unwrap_or_default();
        assert!(e.contains("document") && e.contains("Preview"), "{e}");
    }

    #[test]
    fn a_loop_that_never_ends_is_stopped() {
        let out = run("while (true) {}", &vars());
        assert!(out.error.as_deref().is_some_and(|e| e.contains("too long")), "{:?}", out.error);
        let out = run("function f() { return f(); } f();", &vars());
        assert!(out.error.is_some(), "runaway recursion is stopped too");
    }
}

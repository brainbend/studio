// Completion rules (issue #82): the same rules in both players, told to the LMS in both SCORM versions.
// The rules are added to a published fixture's page data, as the exporter does for a project that has them.
const test = require('node:test');
const assert = require('node:assert/strict');
const { fixture, boot, $$, click } = require('./helpers');

const withRules = (rules) => (html) => html.replace(/"pass_mark":(\d+)/, (m) => `${m},"completion":${JSON.stringify(rules)}`);
const wlClick = (w, sel) => click(w, w.document.querySelector(sel));
const block = (w, id) => w.document.querySelector(`.wl-block[data-bid="${id}"]`);
const openModule = (w, i) => click(w, w.document.querySelectorAll('.wl-mcard')[i]);

for (const mode of ['1.2', '2004']) {
  const dir = () => fixture(mode === '1.2' ? 'quiz12' : 'quiz2004');
  const status = (store) => store[mode === '1.2' ? 'cmi.core.lesson_status' : 'cmi.completion_status'];
  const success = (store) => store[mode === '1.2' ? 'cmi.core.lesson_status' : 'cmi.success_status'];
  const nextBtn = (w) => $$(w, '#nav button').find((b) => b.getAttribute('aria-label') === 'Next');
  const start = (w) => click(w, $$(w, '.obj').find((o) => /Start quiz/.test(o.textContent)));

  test(`completion rules, media lesson, SCORM ${mode}: viewing enough slides completes it before the quiz`, () => {
    const { w, store } = boot(dir(), mode, {}, null, withRules({ viewed_count: 2 }));
    assert.equal(status(store), 'incomplete', 'one slide viewed is not enough');
    start(w);
    assert.equal(status(store), 'completed', 'two slides viewed');
    if (mode === '2004') assert.equal(store['cmi.success_status'], undefined, 'no quiz result yet, so no pass or fail');
  });

  test(`completion rules, media lesson, SCORM ${mode}: a finished quiz that is failed completes it as failed`, () => {
    const { w, store } = boot(dir(), mode, {}, null, withRules({ quiz_completed: true }));
    start(w);
    assert.equal(status(store), 'incomplete', 'the quiz is not done');
    const q1 = $$(w, '.slide')[1];
    q1.querySelector('input[value=b]').checked = true; click(w, q1.querySelector('.q-submit')); click(w, nextBtn(w));
    const q2 = $$(w, '.slide')[2];
    q2.querySelector('input[value=c]').checked = true; click(w, q2.querySelector('.q-submit')); click(w, nextBtn(w));
    // 1.2 has one status, where failed outranks completed; 2004 keeps them apart.
    assert.equal(success(store), 'failed');
    if (mode === '2004') assert.equal(store['cmi.completion_status'], 'completed');
  });

  test(`completion rules, media lesson, SCORM ${mode}: "all of these" waits for every one, "any of these" for the first`, () => {
    const all = boot(dir(), mode, {}, null, withRules({ viewed_count: 2, quiz_passed: true }));
    start(all.w);
    assert.equal(status(all.store), 'incomplete', 'two slides viewed, but the quiz is not passed');
    const any = boot(dir(), mode, {}, null, withRules({ viewed_count: 2, quiz_passed: true, any: true }));
    start(any.w);
    assert.equal(status(any.store), 'completed', 'either one is enough');
  });
}

test('completion rules, web lesson, SCORM 1.2: all sections viewed completes it with no quiz needed', () => {
  const { w, store } = boot(fixture('weblesson12'), '1.2', {}, null, withRules({ all_viewed: true }));
  assert.equal(store['cmi.core.lesson_status'], 'incomplete');
  openModule(w, 0);
  wlClick(w, '.wl-block[data-bid="gate"] button');
  openModule(w, 1);
  assert.equal(w.document.getElementById('done').hidden, false, 'every block has appeared on the screen');
  assert.ok(['completed', 'passed', 'failed'].includes(store['cmi.core.lesson_status']), store['cmi.core.lesson_status']);
});

test('completion rules, web lesson, SCORM 2004: a quiz that is completed but failed reports completed and failed', () => {
  const { w, store } = boot(fixture('weblesson2004'), '2004', {}, null, withRules({ quiz_completed: true }));
  openModule(w, 0);
  wlClick(w, '.wl-block[data-bid="gate"] button');
  openModule(w, 1);
  const q = block(w, 'q1');
  click(w, q.querySelectorAll('.choice input')[1]);
  click(w, q.querySelector('.q-submit'));
  assert.equal(store['cmi.completion_status'], 'completed');
  assert.equal(store['cmi.success_status'], 'failed');
});

test('completion rules, media lesson: "A Trigger Completes It" off leaves a Complete Course trigger out', () => {
  const run = (rules) => {
    const { w, store } = boot(fixture('course12'), '1.2', {}, null, rules ? withRules(rules) : null);
    click(w, $$(w, '.obj').find((o) => o.textContent === 'Done'));
    return store['cmi.core.lesson_status'];
  };
  assert.equal(run(null), 'completed', 'by default a trigger completes it');
  assert.equal(run({ ignore_trigger: true, all_viewed: true }), 'incomplete', 'with it off, the trigger does nothing');
});

// What counts as complete, for both players. `rules` is the project's CompletionRules; `s` says where the learner is:
//   units    how many slides (sections) there are        viewed    how many of them have appeared on the screen
//   quizzes  how many questions there are                answered  how many of them are answered     passed  whether the score reaches the pass mark
// Returns true or false, or null when no rule is ticked that can apply (the caller then uses its own default).
function bbCompletion(rules, s) {
  var checks = [];
  if (rules.all_viewed) checks.push(s.viewed >= s.units);
  if (rules.viewed_count != null && rules.viewed_count > 0) checks.push(s.viewed >= Math.min(rules.viewed_count, s.units));
  if (rules.quiz_completed && s.quizzes > 0) checks.push(s.answered >= s.quizzes);
  if (rules.quiz_passed && s.quizzes > 0) checks.push(s.answered >= s.quizzes && !!s.passed);
  if (!checks.length) return null;
  return rules.any ? checks.some(Boolean) : checks.every(Boolean);
}

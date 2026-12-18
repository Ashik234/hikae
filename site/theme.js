// Light/dark switch. A plain (blocking) script in <head>, so the saved theme is set before the
// page paints and there is no flash. The first visit follows the system; the switch remembers.
(function () {
  var KEY = 'hikae-theme';
  var root = document.documentElement;
  var saved = null;
  try {
    saved = localStorage.getItem(KEY);
  } catch (e) {}
  root.dataset.theme =
    saved === 'light' || saved === 'dark'
      ? saved
      : window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches
        ? 'dark'
        : 'light';

  document.addEventListener('DOMContentLoaded', function () {
    var button = document.getElementById('theme-toggle');
    if (!button) return;
    function sync() {
      var dark = root.dataset.theme === 'dark';
      button.setAttribute('aria-label', dark ? 'Switch to light theme' : 'Switch to dark theme');
      button.title = dark ? 'Light theme' : 'Dark theme';
    }
    sync();
    button.addEventListener('click', function () {
      root.dataset.theme = root.dataset.theme === 'dark' ? 'light' : 'dark';
      try {
        localStorage.setItem(KEY, root.dataset.theme);
      } catch (e) {}
      sync();
    });
  });
})();

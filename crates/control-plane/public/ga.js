// Google Analytics 4, only for visitors who say yes. Until then nothing is requested from Google
// and no Google cookie is set. The measurement ID comes from this script tag's data-ga-id.
(function () {
  var id = document.currentScript && document.currentScript.getAttribute('data-ga-id');
  var notice = document.getElementById('cookies');
  if (!id || !notice) return;

  // Holds the answer and when it was given: "yes 1798000000000". It counts for 12 months.
  var KEY = 'analytics-consent';
  var A_YEAR = 365 * 24 * 60 * 60 * 1000;
  var signal = navigator.globalPrivacyControl === true;
  var question = notice.querySelector('[data-question]');
  var signalled = notice.querySelector('[data-signalled]');
  var opener = null;
  var loaded = false;

  function answer() {
    if (signal) return 'no';
    var given;
    try { given = /^(yes|no) (\d+)$/.exec(localStorage.getItem(KEY)); } catch (e) { /* Not remembered. */ }
    var age = given ? Date.now() - Number(given[2]) : -1;
    return age >= 0 && age < A_YEAR ? given[1] : null;
  }

  function start() {
    window['ga-disable-' + id] = false;
    if (loaded) return;
    loaded = true;
    window.dataLayer = window.dataLayer || [];
    window.gtag = function () { window.dataLayer.push(arguments); };
    window.gtag('js', new Date());
    // Visits only: nothing for advertising.
    window.gtag('config', id, { allow_google_signals: false, allow_ad_personalization_signals: false });
    var s = document.createElement('script');
    s.async = true;
    s.src = 'https://www.googletagmanager.com/gtag/js?id=' + encodeURIComponent(id);
    document.head.appendChild(s);
  }

  // Stops a tag that is already running, and removes the cookies it left on this site.
  function stop() {
    window['ga-disable-' + id] = true;
    var host = location.hostname.split('.');
    document.cookie.split(';').forEach(function (cookie) {
      var name = cookie.split('=')[0].trim();
      if (!/^_ga(_|$)/.test(name)) return;
      var gone = name + '=; Max-Age=0; Path=/';
      document.cookie = gone;
      for (var i = 0; i < host.length - 1; i++) document.cookie = gone + '; Domain=.' + host.slice(i).join('.');
    });
    if (!loaded) return;
    // A running tag holds events back, and sends them when the page closes. Take away its ways of
    // sending, then start over with a fresh page that never loads it.
    navigator.sendBeacon = function () { return true; };
    window.fetch = function () { return new Promise(function () {}); };
    location.reload();
  }

  function show() {
    question.hidden = signal;
    signalled.hidden = !signal;
    notice.hidden = false;
  }

  function close() {
    notice.hidden = true;
    if (opener) opener.focus();
    opener = null;
  }

  notice.addEventListener('click', function (event) {
    var button = event.target.closest('[data-answer]');
    if (!button) return;
    var value = button.getAttribute('data-answer');
    if (value !== 'close') {
      try { localStorage.setItem(KEY, value + ' ' + Date.now()); } catch (e) { /* Asked again next time. */ }
      if (value === 'yes') start(); else stop();
    }
    close();
  });

  document.addEventListener('click', function (event) {
    var button = event.target.closest('[data-cookie-settings]');
    if (!button) return;
    opener = button;
    show();
    notice.focus();
  });

  // An answer given in another tab counts here too.
  addEventListener('storage', function (event) {
    if (event.key !== KEY && event.key !== null) return;
    if (answer() === 'yes') start(); else stop();
    if (answer()) close();
  });

  if (answer() === 'yes') start(); else stop();
  if (!answer()) show();
})();

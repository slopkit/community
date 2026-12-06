// Page views (and the web vitals, scroll and engagement metrics that come
// with them) to the SlopKit collector, through the vendored
// @slopkit/web-analytics build. `ui::frame` loads this only when the hub has
// ANALYTICS_WRITE_KEY; without JS nothing is sent.
//
// Clicks are off: a Click carries the clicked element's text, which here is
// Members' names and Suggestion titles. Page views stay anonymous (the
// cookie id), never tied to a Member.
(() => {
  const script = document.currentScript;
  const sdk = window.slopkit;
  if (!script || !sdk) return;
  try {
    sdk.init({
      host: script.dataset.host,
      writeKey: script.dataset.writeKey,
      instruments: { clicks: false },
    });
  } catch {
    // Analytics never break a page.
  }
})();

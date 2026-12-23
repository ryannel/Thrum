// The scene's own control, bound to the page object once there is a picture.
export default function words(page, { element, bindControls }) {
  const view = bindControls(element.querySelector('#sun'), page);
  (function refresh() {
    view.refresh();
    requestAnimationFrame(refresh);
  })();
}

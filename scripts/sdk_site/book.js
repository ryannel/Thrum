// The book's pages: the contents menu at narrow widths, and the kit games played in their chapters.
"use strict";

const menu = document.querySelector(".menu");
const contents = document.querySelector("#contents");
if (menu && contents) {
  menu.addEventListener("click", () => {
    const open = document.body.classList.toggle("contents-open");
    menu.setAttribute("aria-expanded", String(open));
  });
  contents.addEventListener("click", (event) => {
    if (event.target.closest("a")) document.body.classList.remove("contents-open");
  });
}

// Keys that would scroll the chapter while the game has the keyboard. The game's page takes the
// keys it binds itself; this keeps the others from moving the page under the player.
const SCROLL_KEYS = new Set([
  "Space", "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "PageUp", "PageDown", "Home", "End",
]);

for (const button of document.querySelectorAll("figure.game .play")) {
  button.addEventListener("click", () => {
    const frame = button.parentElement;
    const game = document.createElement("iframe");
    game.src = button.dataset.src;
    game.title = button.textContent.trim();
    game.allow = "gamepad; fullscreen; autoplay";
    game.addEventListener("load", () => {
      const inner = game.contentWindow;
      inner.addEventListener("keydown", (event) => {
        if (SCROLL_KEYS.has(event.code)) event.preventDefault();
      }, { capture: true });
      // A game that takes the mouse cancels the press's default, which would otherwise give its
      // frame the keyboard: coming back to the game must still hand it the keys.
      for (const type of ["pointerdown", "mousedown", "touchstart"]) {
        inner.addEventListener(type, () => {
          if (document.activeElement !== game) game.focus();
          inner.focus();
        }, { capture: true, passive: true });
      }
      game.focus();
      inner.focus();
    });
    frame.replaceChildren(game);
    frame.classList.add("playing");
    game.focus();
  });
}

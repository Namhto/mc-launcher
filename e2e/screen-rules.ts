import type { Page } from "playwright-core";

/**
 * The filled buttons that can be seen on the screen and pressed. A screen has one at most, also when a
 * list has the same action in each of its rows.
 */
export async function filledActions(page: Page) {
  const buttons = page.locator("main .button-primary:not([aria-disabled=true])").filter({ visible: true });
  return buttons.allInnerTexts();
}

/** The windows that every screen is looked at in: the smallest, the first one, Full HD and 4K at 150 %. */
export const WINDOWS = [
  { width: 960, height: 600 },
  { width: 1280, height: 800 },
  { width: 1920, height: 1000 },
  { width: 2560, height: 1360 },
];

/** How wide the content of a screen may be: settings and forms, and everything else. */
export const WIDTHS = { form: 720, list: 1080 };

interface Frame {
  /** Of the content. */
  width: number;
  /** Of the title and the tabs, when they are wider than what is below them. */
  head?: number;
}

/**
 * What the screen that is open does against the rules of the frame, in the window as it is now: "Window sizes
 * and hierarchy" in docs/knowledge/ui-conventions.md. Nothing when all is well.
 */
export function frameProblems(page: Page, { width, head = width }: Frame) {
  return page.evaluate(
    ({ width, head }) => {
      const problems: string[] = [];
      const root = document.documentElement;
      // The room of the scrollbar stays free, and the page itself takes the rest.
      const room = document.body.offsetWidth;
      root.scrollTop = 0;
      const main = document.querySelector("main")!;
      const named = (part: Element) =>
        `${part.tagName.toLowerCase()}.${part.className.toString()} "${(part.textContent ?? "").slice(0, 40)}"`;
      const isSeen = (part: Element) => part.checkVisibility({ visibilityProperty: true }) && part.getBoundingClientRect().width > 0;
      // What only a screen reader says takes no room.
      const seen = [...document.querySelectorAll("body *")].filter((part) => isSeen(part) && !part.closest("svg svg, svg > *, .only-heard"));

      if (root.scrollWidth > room) problems.push(`scrolls sideways by ${root.scrollWidth - room}`);
      // What stands beside the sidebar on purpose would look like something that its part is too narrow for.
      // `nameBeside` looks at the names.
      const beside = [...document.querySelectorAll<HTMLElement>(".sidebar-arrow, .sidebar-collapsed :is(.sidebar-label, .brand-name)")];
      for (const part of beside) {
        const { left, right } = part.getBoundingClientRect();
        if (left < -0.5 || right > room + 0.5) problems.push(`outside of the window: ${named(part)}`);
        part.style.display = "none";
      }
      for (const part of seen) {
        const { left, right } = part.getBoundingClientRect();
        if (left < -0.5 || right > room + 0.5) problems.push(`outside of the window: ${named(part)}`);
        const { overflowX, overflowY, textOverflow, display, webkitLineClamp } = getComputedStyle(part);
        if (display === "inline" || part.closest("svg") || part.matches("input, select")) continue;
        // Dots say that there is more, and what scrolls up and down shows it.
        if (textOverflow !== "ellipsis" && part.scrollWidth > part.clientWidth + 1) problems.push(`cut off at the side: ${named(part)}`);
        const hasDots = webkitLineClamp !== "none";
        if (!hasDots && ["hidden", "clip"].includes(overflowY) && part.scrollHeight > part.clientHeight + 1) problems.push(`cut off below: ${named(part)}`);
        if (overflowX === "scroll") problems.push(`scrolls sideways: ${named(part)}`);
      }
      for (const part of beside) part.style.display = "";

      // An empty field has its name inside, and a name that is too long ends without a sign.
      const pen = document.createElement("canvas").getContext("2d")!;
      for (const field of seen.filter((part) => part.matches("input:placeholder-shown")) as HTMLInputElement[]) {
        const { font, paddingLeft, paddingRight } = getComputedStyle(field);
        pen.font = font;
        const room = field.clientWidth - parseFloat(paddingLeft) - parseFloat(paddingRight);
        if (pen.measureText(field.placeholder).width > room + 1) problems.push(`its name is cut off: "${field.placeholder}"`);
      }

      for (const control of seen.filter((part) => part.matches("a, button, input, select, textarea, summary, [role=button]"))) {
        // What stands in a label is pressed with all that is in it: a round choice, the box of a search.
        // The name in a row of the list is pressed anywhere in the row.
        const target = control.closest("label") ?? (control.matches(".entry-row h2 > a") ? control.closest("li")! : control);
        const box = target.getBoundingClientRect();
        if (box.width < 44 || box.height < 44) problems.push(`${Math.round(box.width)} by ${Math.round(box.height)} is too small: ${named(target)}`);
      }

      // A control that another one lies over is pressed only in a part of what the player sees of it. What is outside of
      // the window or behind the notice scrolls into view, and the name in a row of a list has the buttons over it.
      const foot = document.querySelector(".form-foot")?.getBoundingClientRect().top ?? innerHeight - 36;
      for (const control of seen.filter((part) => part.matches("main a, main button") && !part.matches(".entry-row h2 > a"))) {
        if (document.querySelector("dialog[open]") && !control.closest("dialog")) continue;
        const { left, right, top, bottom } = control.getBoundingClientRect();
        const middle = [(left + right) / 2, (top + bottom) / 2] as const;
        const points = [[middle[0], top + 2], [middle[0], bottom - 2], [left + 2, middle[1]], [right - 2, middle[1]], [left + 6, top + 6], [right - 6, top + 6], [left + 6, bottom - 6], [right - 6, bottom - 6]] as const;
        for (const [x, y] of points) {
          const there = y < 0 || y > (control.closest(".form-foot") ? innerHeight - 36 : foot) ? undefined : document.elementFromPoint(x, y)?.closest("a, button");
          if (!there || there === control) continue;
          problems.push(`${named(there)} lies over: ${named(control)}`);
          break;
        }
      }

      // The notice, once and at the lower edge, also at the end of a long screen.
      const words = "Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.";
      if (document.body.innerText.split("Not an official").length !== 2) problems.push("the notice is not there once");
      const notice = seen.find((part) => part.textContent === words && part.childElementCount === 0);
      const sidebar = document.querySelector(".sidebar")?.getBoundingClientRect().right ?? 0;
      for (const top of [0, root.scrollHeight]) {
        root.scrollTop = top;
        const box = notice?.getBoundingClientRect();
        const line = document.createRange();
        if (notice) line.selectNodeContents(notice);
        const text = line.getBoundingClientRect();
        if (box?.bottom !== innerHeight || box.height !== 36 || Math.abs(box.left - sidebar) > 1) problems.push("the notice is not at the lower edge");
        // The line is a little higher than its letters, and how much depends on the scale of the display.
        if (Math.abs(innerHeight - text.bottom - 12) > 2.5) problems.push(`${innerHeight - text.bottom} px below the notice`);
        const last = Math.max(...[...main.children].filter(isSeen).map((part) => part.getBoundingClientRect().bottom));
        if (top > 0 && last > innerHeight - 35) problems.push("the end of the screen is behind the notice");
        const foot = document.querySelector(".form-foot")?.getBoundingClientRect();
        if (foot && Math.abs(innerHeight - 36 - foot.bottom) > 1) problems.push("the end of the form is not above the notice");
      }
      root.scrollTop = 0;
      const tray = document.querySelector(".task-tray")?.getBoundingClientRect();
      if (tray && tray.bottom > innerHeight - 36) problems.push("the task tray is over the notice");

      const edge = sidebar + 32;
      for (const part of [...main.children].filter(isSeen)) {
        const box = part.getBoundingClientRect();
        const most = part.matches(".screen-back, .screen-head, .tabs") ? head : width;
        if (Math.abs(box.left - edge) > 1) problems.push(`${box.left - sidebar} px from the sidebar: ${named(part)}`);
        if (box.width > most + 0.5) problems.push(`${Math.round(box.width)} px wide: ${named(part)}`);
      }
      const title = document.querySelector("h1")!.getBoundingClientRect();
      const from = document.querySelector(".screen-back") ? 58 : 28;
      if (Math.abs(title.top - from) > 1) problems.push(`the title is ${title.top} px from the top and not ${from}`);
      const above = document.querySelector(".screen-back > span");
      if (above) {
        const line = document.createRange();
        line.selectNodeContents(above);
        if (line.getBoundingClientRect().bottom > title.top) problems.push(`goes into the title: ${above.textContent}`);
      }

      // The line under the title is one line, so that what is below it is as high as on every other screen.
      for (const about of [...main.querySelectorAll(".screen-head p")].filter(isSeen)) {
        const lines = about.getBoundingClientRect().height / parseFloat(getComputedStyle(about).lineHeight);
        if (Math.round(lines) !== 1) problems.push(`takes ${Math.round(lines)} lines: ${named(about)}`);
      }
      for (const words of [...main.querySelectorAll(".row-words")].filter(isSeen)) {
        const boxes = [...words.children].filter(isSeen).map((part) => part.getBoundingClientRect()).filter(({ height }) => height > 0);
        if (boxes.some((box, at) => at > 0 && box.top < boxes[at - 1]!.bottom - 0.5)) problems.push(`one text is over another: ${named(words)}`);
      }
      const middle = ({ top, bottom }: DOMRect) => (top + bottom) / 2;
      for (const control of [...main.querySelectorAll(".row:not(.row-steady) > .row-control > :not([role=status])")].filter(isSeen)) {
        const off = middle(control.getBoundingClientRect()) - middle(control.closest(".row")!.getBoundingClientRect());
        if (Math.abs(off) > 1) problems.push(`${off} px from the middle of its row: ${named(control)}`);
      }
      const tasks = document.querySelector(".task-tray-button");
      if (tasks) {
        const box = tasks.getBoundingClientRect();
        // Collapsed, the words stand beside the button, and the number of the tasks is in it.
        const isCollapsed = document.querySelector(".sidebar-collapsed") !== null;
        const inside = [...tasks.querySelectorAll(`${isCollapsed ? ".task-tray-sign" : ".task-tray-counts"}, .task-bar`)].map((part) => part.getBoundingClientRect());
        if (Math.abs(inside[0]!.top - box.top - (box.bottom - inside.at(-1)!.bottom)) > 1) problems.push("the button of the tasks has its words not in the middle");
      }

      // The log of a game keeps its lines, and the command is no sentence.
      const texts = document.createTreeWalker(main, NodeFilter.SHOW_TEXT);
      while (texts.nextNode()) {
        const around = texts.currentNode.parentElement!;
        if (!isSeen(around) || around.closest("h1, .screen-head p, .game-log-lines, code")) continue;
        // What ends in dots is as wide as its part.
        if (getComputedStyle(around).textOverflow === "ellipsis") continue;
        const line = document.createRange();
        line.selectNodeContents(texts.currentNode);
        if ([...line.getClientRects()].some((box) => box.width > 600.5)) problems.push(`a line of more than 600 px: ${named(around)}`);
        // A name or a number may be too long for a cell, and a word may not.
        if (!around.closest("td, thead th")) continue;
        for (const word of texts.currentNode.textContent!.matchAll(/(?<=^|\s)[A-Za-z]{2,14}(?=[\s.,]|$)/g)) {
          line.setStart(texts.currentNode, word.index);
          line.setEnd(texts.currentNode, word.index + word[0].length);
          if (line.getClientRects().length > 1) problems.push(`breaks the word "${word[0]}": ${named(around)}`);
        }
      }
      return problems;
    },
    { width, head },
  );
}

/** Collapses the sidebar without the arrow, which would close what is open, or expands it again. */
export const setCollapsed = (page: Page, collapsed: boolean) =>
  page.evaluate((collapsed) => document.querySelector(".sidebar")!.classList.toggle("sidebar-collapsed", collapsed), collapsed);

/** Whether a button of the screen that is open can be pressed without scrolling, above the notice. */
export async function isInView(page: Page, name: string) {
  const { y, height } = (await page.getByRole("main").getByRole("button", { name }).boundingBox())!;
  return y >= 0 && y + height <= page.viewportSize()!.height - 36;
}

/** What the keyboard reaches on the screen that is open and cannot be seen whole above the notice, or above the end of a form. */
export async function behindTheNotice(page: Page) {
  const hidden: string[] = [];
  await page.evaluate(() => {
    document.documentElement.scrollTop = 0;
    document.querySelector<HTMLElement>("h1")!.focus();
  });
  for (let reached = 0; reached < 200; reached++) {
    await page.keyboard.press("Tab");
    const at = await page.evaluate(() => {
      const element = document.activeElement;
      if (!element?.closest("main")) return undefined;
      const { top, bottom } = (element.closest("label") ?? element).getBoundingClientRect();
      const foot = document.querySelector(".form-foot");
      const edge = foot && !foot.contains(element) ? foot.getBoundingClientRect().top : innerHeight - 36;
      return { name: element.textContent || element.getAttribute("aria-label") || element.tagName, isClear: top >= 0 && bottom <= edge };
    });
    if (!at) return { reached, hidden };
    if (!at.isClear) hidden.push(at.name);
  }
  throw new Error("The keyboard does not leave the screen");
}

/**
 * What a screen shows only in its details: a folder path, an ID, a hash, or the name of a build such
 * as "fabric-loader-0.16.14-1.21.11" or "0.16.14+build.3".
 */
export const TECHNICAL = new RegExp(
  [
    /\b[a-z]:[\\/]/, // C:\Games, and not https://
    /\\\w/, // \\server\games and instances\fabric
    /%\w+%/, // %APPDATA%
    /~\/\w|(^|[\s("'])(\/\w+|\.{1,2})\/\w/, // ~/games, /home/player and ../mods
    /\b[0-9a-f]{8}-[0-9a-f]{4}-/,
    /\b[0-9a-f]{32,}\b/,
    /(fabric|quilt|forge|loader)[a-z-]*-\d|\d-(neo)?forge/, // fabric-loader-0.16.14
    /\.\d+\+\w/, // 0.16.14+build.3
  ]
    .map((each) => each.source)
    .join("|"),
  "i",
);

/**
 * The name that stands beside a sign of the collapsed sidebar now, when it is in the middle of its item, close to it
 * and nothing covers it or cuts it off. Nothing when there is none.
 */
export function nameBeside(page: Page) {
  return page.evaluate(async () => {
    // Where the browser scrolled to an item, its name follows with the next picture.
    await new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn)));
    const shown = [...document.querySelectorAll<HTMLElement>(".sidebar-label")].filter((name) => getComputedStyle(name).display !== "contents" && getComputedStyle(name).opacity === "1");
    if (shown.length === 0) return undefined;
    if (shown.length > 1) return `${shown.length} names at once`;
    const [name] = shown as [HTMLElement];
    const [box, item] = [name, name.parentElement!].map((part) => part.getBoundingClientRect()) as [DOMRect, DOMRect];
    const words = name.innerText.replace(/\s+/g, " ").trim();
    const off = (box.top + box.bottom - item.top - item.bottom) / 2;
    if (Math.abs(off) > 1) return `${words}, ${off} px from the middle of its item`;
    if (box.left < item.right || box.left > item.right + 8) return `${words}, ${box.left - item.right} px beside its item`;
    if (box.top < 0 || box.bottom > innerHeight) return `${words}, not whole in the window`;
    // The pointer goes through it, and so would a look at what is there.
    name.style.pointerEvents = "auto";
    const isWhole = [box.left + 2, box.right - 2].every((x) => [box.top + 4, box.bottom - 4].every((y) => name.contains(document.elementFromPoint(x, y))));
    name.style.pointerEvents = "";
    return isWhole ? words : `${words}, covered or cut off`;
  });
}

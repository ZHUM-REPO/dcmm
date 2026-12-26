// The page of a plugin, and all that runs in its frame. The plugin's own script
// runs in a worker, where there is no page, no storage and no way to the
// internet. What it wants to show it hands over as HTML, and this builds it
// anew from elements that can do no harm. Nothing the worker says is trusted.
(() => {
  const { script, api } = document.documentElement.dataset;
  const root = document.getElementById("plugin");
  const own = new URL(".", document.baseURI).href;
  const SVG = "http://www.w3.org/2000/svg";
  const MOST_HTML = 4_000_000;
  const MOST_ELEMENTS = 20_000;
  /** Messages in a second; a page counts as one for each 20,000 letters. */
  const MOST_MESSAGES = 2_000;

  const words = (text) => new Set(text.trim().split(/\s+/));
  const ELEMENTS = words(`
    a abbr article aside b blockquote br button caption code col colgroup dd del details div dl dt em fieldset figcaption figure footer
    h1 h2 h3 h4 h5 h6 header hr i img input ins kbd label legend li main mark meter nav ol optgroup option output p pre progress q s samp
    section select small span strong sub summary sup table tbody td textarea tfoot th thead time tr u ul var wbr`);
  const SHAPES = words("svg g path rect circle ellipse line polyline polygon text tspan title defs linearGradient radialGradient stop clipPath");
  const ATTRIBUTES = words(`
    class id title lang dir hidden role tabindex style alt width height colspan rowspan scope span start reversed value placeholder
    checked selected disabled readonly min max step maxlength minlength rows cols for label open multiple size datetime low high optimum
    viewBox d x y x1 x2 y1 y2 cx cy r rx ry points transform fill stroke stroke-width stroke-linecap stroke-linejoin stroke-dasharray
    stroke-opacity fill-opacity opacity text-anchor dominant-baseline font-size font-weight offset stop-color stop-opacity gradientUnits
    gradientTransform clip-path preserveAspectRatio`);
  // No passwords and no files: nobody checked who asks.
  const FIELDS = words("text search number range checkbox radio color date time");

  const toWindow = (message) => parent.postMessage({ dcmm: 1, ...message }, "*");
  const complained = new Set();
  const complain = (text) => {
    if (complained.has(text) || complained.size > 50) return;
    complained.add(text);
    toWindow({ problem: text });
  };

  // ---- building what the plugin wants to show ---------------------------------

  const isField = (element) => element.matches("input, select, textarea");

  /** The address of a file of its package; null for anything else. */
  function ownFile(path) {
    const places = path.split("/");
    if (/^[a-z][a-z0-9+.-]*:/i.test(path) || places.some((place) => ["", ".", ".."].includes(place))) return null;
    return own + places.map(encodeURIComponent).join("/");
  }

  let left = 0;

  function copyOf(node) {
    if (node.nodeType === Node.TEXT_NODE) return document.createTextNode(node.data);
    if (node.nodeType !== Node.ELEMENT_NODE) return null;
    const shape = node.namespaceURI === SVG;
    const name = node.localName;
    if (!(shape ? SHAPES : ELEMENTS).has(name)) {
      complain(`<${name}> cannot be shown and was left out`);
      return null;
    }
    if (--left < 0) return null;
    const copy = document.createElementNS(shape ? SVG : "http://www.w3.org/1999/xhtml", name);
    for (const { name: key, value } of node.attributes) {
      if (ATTRIBUTES.has(key) || /^(aria|data)-[a-z-]+$/.test(key)) copy.setAttribute(key, value);
    }
    if (name === "input") copy.setAttribute("type", FIELDS.has(node.getAttribute("type")) ? node.getAttribute("type") : "text");
    // Only on fields: a picture's name would take the place of the document's own functions.
    if (isField(copy) && node.hasAttribute("name")) copy.setAttribute("name", node.getAttribute("name"));
    if (name === "input" || name === "textarea") copy.setAttribute("autocomplete", "off");
    if (name === "button") copy.setAttribute("type", "button");
    if (name === "img") {
      const src = node.getAttribute("src") ?? "";
      const at = /^data:image\//i.test(src) ? src : ownFile(src);
      if (at) copy.setAttribute("src", at);
      else complain(`a picture from ${src.slice(0, 80)} was left out: only pictures of its package can be shown`);
    }
    if (name === "a" && /^https:\/\//i.test(node.getAttribute("href") ?? "")) {
      // Never a real link: the window asks before it opens anything.
      const href = node.getAttribute("href");
      for (const [key, value] of Object.entries({ "data-href": href, title: copy.title || href, role: "link", tabindex: "0" })) copy.setAttribute(key, value);
    }
    for (const child of node.childNodes) {
      const inside = copyOf(child);
      if (inside) copy.append(inside);
    }
    return copy;
  }

  /** Whether `now` can become `next`: the same kind of thing, with the same id. */
  const alike = (now, next) => now.nodeName === next.nodeName && (now.id ?? "") === (next.id ?? "") && now.type === next.type;

  /** Brings the children of `now` to those of `next`. What stays keeps its
   *  place on the screen, the focus, and what somebody typed. */
  function bring(now, next) {
    const named = new Map([...now.children].filter((c) => c.id).map((c) => [c.id, c]));
    let at = now.firstChild;
    for (const wanted of [...next.childNodes]) {
      const kept = named.get(wanted.id) ?? at;
      if (!kept || !alike(kept, wanted)) {
        now.insertBefore(wanted, at);
        continue;
      }
      if (kept === at) at = at.nextSibling;
      else now.insertBefore(kept, at);
      if (kept.nodeType === Node.TEXT_NODE) {
        if (kept.data !== wanted.data) kept.data = wanted.data;
        continue;
      }
      // What somebody opened stays open.
      for (const { name } of [...kept.attributes]) if (!wanted.hasAttribute(name) && name !== "open") kept.removeAttribute(name);
      for (const { name, value } of wanted.attributes) if (kept.getAttribute(name) !== value) kept.setAttribute(name, value);
      // Ticks and choices are what the plugin says; a text somebody typed stays.
      if (kept.localName === "input") kept.checked = wanted.hasAttribute("checked");
      if (kept.localName === "option") kept.selected = wanted.hasAttribute("selected");
      bring(kept, wanted);
    }
    while (at) {
      const gone = at;
      at = at.nextSibling;
      gone.remove();
    }
  }

  let coming = null;
  let shown = false;
  let restUntil = 0;
  /** For the fields of the page that is coming. */
  let filling = {};

  function show(html) {
    if (html.length > MOST_HTML) return complain("its page is too large to be shown");
    // Only the newest counts, and only once for each picture on the screen.
    if (coming === null) setTimeout(() => requestAnimationFrame(build), Math.max(0, restUntil - performance.now()));
    coming = html;
    shown = true;
  }

  function build() {
    const began = performance.now();
    left = MOST_ELEMENTS;
    const next = document.createElement("main");
    const { head, body } = new DOMParser().parseFromString(coming, "text/html");
    for (const node of [...head.childNodes, ...body.childNodes]) {
      const copy = copyOf(node);
      if (copy) next.append(copy);
    }
    coming = null;
    if (left < 0) complain(`its page has more than ${MOST_ELEMENTS} elements; the rest was left out`);
    bring(root, next);
    fill(filling);
    filling = {};
    // DCMM's own window needs its time as well: a page that takes long is built less often.
    const took = performance.now() - began;
    if (took > 20) restUntil = performance.now() + took * 4;
  }

  // ---- what somebody does on the page -----------------------------------------

  const valueOf = (field) => {
    if (field.type === "checkbox") return field.checked;
    if (field.type === "number" || field.type === "range") return Number.isNaN(field.valueAsNumber) ? null : field.valueAsNumber;
    if (field.type === "select-multiple") return [...field.selectedOptions].map((o) => o.value);
    return field.value;
  };
  function fields() {
    const all = {};
    for (const field of root.querySelectorAll("[name]")) {
      if (isField(field) && (field.type !== "radio" || field.checked)) all[field.getAttribute("name")] = valueOf(field);
    }
    return all;
  }

  const fill = (values) => {
    for (const field of root.querySelectorAll("[name]")) {
      const name = field.getAttribute("name");
      if (!isField(field) || !Object.hasOwn(values, name)) continue;
      if (field.type === "checkbox") field.checked = values[name] === true;
      else if (field.type === "radio") field.checked = field.value === values[name];
      else field.value = values[name] ?? "";
    }
  };

  let worker = null;
  const tell = (event, data = null) => worker?.postMessage({ event, data });
  let asked = 0;

  root.addEventListener("click", ({ target }) => {
    const link = target.closest("[data-href]");
    if (link) return toWindow({ id: --asked, call: "open", args: [link.dataset.href] });
    const on = target.closest("[data-do]");
    if (on && !isField(on)) tell("do", { what: on.dataset.do, value: on.dataset.value ?? null, fields: fields() });
  });
  root.addEventListener("change", ({ target }) => {
    if (target.dataset.do) tell("do", { what: target.dataset.do, value: valueOf(target), fields: fields() });
  });
  root.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && e.target.matches("[data-href]")) e.target.click();
  });

  // ---- the worker --------------------------------------------------------------

  let second = 0;
  let messages = 0;
  /** Lines before the plugin's own first one. */
  let before = 0;

  /** What went wrong and where. The places are in what was put together below;
   *  these are the plugin's own. */
  const told = ([what, stack]) =>
    `${stack.includes(what) ? "" : `${what} `}${stack}`.replace(/blob:\S+?:(\d+):(\d+)/g, (_, line, column) => `${decodeURI(script)}:${line - before}:${column}`);

  /** Something went wrong in the script. Without a page there is nothing to go on with. */
  const failed = (what) => (shown ? toWindow({ problem: what }) : stop(what));

  function stop(why) {
    worker?.terminate();
    worker = null;
    toWindow({ problem: why });
    const note = document.createElement("p");
    note.className = "stopped";
    note.textContent = `This plugin stopped: ${why}`;
    document.body.prepend(note);
  }

  function hear({ data: said }) {
    const now = Math.floor(performance.now() / 1000);
    const weight = 1 + (typeof said?.show === "string" ? said.show.length / 20_000 : 0);
    messages = now === second ? messages + weight : weight;
    second = now;
    if (messages > MOST_MESSAGES) return stop("it sends more than DCMM can take.");
    if (typeof said?.show === "string") show(said.show);
    else if (said?.fill && typeof said.fill === "object") coming === null ? fill(said.fill) : Object.assign(filling, said.fill);
    else if (typeof said?.log === "string") toWindow({ log: said.log });
    else if (Array.isArray(said?.problem)) toWindow({ problem: told(said.problem.map(String)) });
    else if (Array.isArray(said?.failed)) failed(told(said.failed.map(String)));
    else if (typeof said?.id === "number" && said.id > 0) {
      if (said.call === "file") void file(said);
      else toWindow({ id: said.id, call: said.call, args: said.args });
    }
  }

  /** A file of the plugin's own package. */
  async function file({ id, args }) {
    try {
      const at = ownFile(String(args?.[0]));
      if (!at) throw new Error("only files of its package can be read");
      const answer = await fetch(at);
      if (!answer.ok) throw new Error(`there is no "${args[0]}" in its package`);
      worker?.postMessage({ id, value: new Uint8Array(await answer.arrayBuffer()) });
    } catch (error) {
      worker?.postMessage({ id, error: error.message });
    }
  }

  function paint({ colors, dark }) {
    const all = document.documentElement;
    for (const [name, value] of Object.entries(colors)) all.style.setProperty(name, value);
    all.style.colorScheme = dark ? "dark" : "light";
  }

  addEventListener("message", ({ source, data: said }) => {
    if (source !== parent || said?.dcmm !== 1) return;
    if (said.event === "theme") paint(said.data);
    if (said.event) tell(said.event, said.event === "theme" ? { dark: said.data.dark } : said.data);
    else if (said.id > 0) worker?.postMessage(said.error === undefined ? { id: said.id, value: said.value } : { id: said.id, error: said.error });
  });

  const read = async (at) => {
    const answer = await fetch(at);
    if (!answer.ok) throw new Error(`${decodeURI(at)} is not there`);
    return answer.text();
  };

  (async () => {
    try {
      const [first, code] = await Promise.all([read(api), read(script)]);
      // In a function, so that the script can wait for answers anywhere.
      const start = `${first}(async () => {\n`;
      before = start.split("\n").length - 1;
      const whole = [start, code, `\n})().catch((e) => self.postMessage({ failed: [String(e), String(e?.stack ?? "")] }));`];
      worker = new Worker(URL.createObjectURL(new Blob(whole, { type: "text/javascript" })));
      worker.onmessage = hear;
      worker.onerror = (e) => {
        e.preventDefault();
        failed(`${e.message || "its script could not be read"} (${decodeURI(script)}:${e.lineno - before})`);
      };
      toWindow({ ready: true });
    } catch (error) {
      stop(error.message);
    }
  })();
})();

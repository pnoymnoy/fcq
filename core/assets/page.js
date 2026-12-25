// Each day is its own packed block (script.day), unpacked when shown or searched; #data is the index.
// Labels (D.labels, translated): all, search, sorts[3], sortLabel, longTip, found ("%n"), none,
// days, results, expand, ranks{}.
// A message: [time, kind, sender (lowercase), html, flags (1 own, 2 mention)]. A sender: [name,
// gender class, rank, profile address, avatar image key].
"use strict";
(async () => {
    const root = document.documentElement;
    const app = document.getElementById("app");
    const unpack = async (el) => {
        const b64 = el.textContent;
        const bytes = Uint8Array.fromBase64 ? Uint8Array.fromBase64(b64) : Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
        return JSON.parse(await new Response(new Response(bytes).body.pipeThrough(new DecompressionStream("gzip"))).text());
    };
    let D;
    try {
        D = await unpack(document.getElementById("data"));
    } catch (e) {
        app.textContent = root.dataset.unsupported;
        return;
    }
    const L = D.labels, days = D.days, people = D.people, single = D.single;
    const packs = document.querySelectorAll("script.day");
    const cache = new Map();
    function day(d) {
        let p = cache.get(d);
        if (p) cache.delete(d);
        else p = unpack(packs[d]);
        cache.set(d, p);
        if (cache.size > 30) cache.delete(cache.keys().next().value);
        return p;
    }
    const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
    const fmt = (pattern, n) => String(pattern || "%n").replace("%n", n);

    app.className = single ? "single" : "";
    app.innerHTML = (single ? "" :
        `<aside id="days"><header><h1>${esc(D.title)}</h1>` +
        `<input type="search" id="q" placeholder="${esc(L.search)}" aria-label="${esc(L.search)}" autocomplete="off">` +
        `<select id="sort" aria-label="${esc(L.sortLabel)}" title="${esc(L.longTip)}">` +
        L.sorts.map((s, i) => `<option value="${i}">${esc(s)}</option>`).join("") + `</select></header>` +
        `<ul id="dayList"></ul></aside>`) +
        `<main><div id="bar"><button id="back">← ${esc(L.days)}</button><span class="where" id="where"></span>` +
        `<button id="results" hidden>${esc(L.results)}</button></div><div id="view"></div></main>`;
    const $ = (id) => document.getElementById(id);
    const view = $("view"), dayList = $("dayList"), where = $("where"), resultsButton = $("results");

    function row(d, j, ms, dated) {
        const [time, kind, who, html, flags] = ms[j];
        const p = people[who];
        let cls = "m k" + kind + (flags & 1 ? " own" : "") + (flags & 2 ? " hl" : "");
        let avatar = "";
        if (p && p[4] && kind !== 5) {
            cls += " av";
            avatar = `<img class="avi" data-k="${esc(p[4])}" alt="">`;
        }
        const stamp = `<span class="t">[${dated ? esc(days[d].date) + " " : ""}${esc(time)}]</span> `;
        let body;
        if (kind === 5 || !p) {
            body = `<span class="b">${html}</span>`;
        } else {
            const rank = p[2] ? `<span class="r r-${esc(p[2])}" title="${esc((L.ranks || {})[p[2]] || "")}"></span>` : "";
            const name = `${rank}<a class="n ${esc(p[1])}" href="${esc(p[3])}" target="_blank" rel="noreferrer noopener">${esc(p[0])}</a>`;
            body = kind === 1 ? `<span class="act">*${name}<span class="b">${html}</span></span>`
                : kind === 3 ? `${name} <span class="b">${html}</span>`
                : `${name}: <span class="b">${html}</span>`;
        }
        return `<div class="${cls}" data-d="${d}" data-j="${j}">${avatar}${stamp}${body}</div>`;
    }

    function missing(img) {
        if (img.classList.contains("avi")) img.remove();
        else img.replaceWith(document.createTextNode(img.alt));
    }
    document.addEventListener("error", (e) => {
        if (e.target instanceof HTMLImageElement && e.target.dataset.k) missing(e.target);
    }, true);

    function finish(el) {
        for (const img of el.querySelectorAll("img[data-k]")) {
            const src = D.img[img.dataset.k];
            if (src) img.src = src; else missing(img);
        }
        for (const ad of el.querySelectorAll(".m.k2")) {
            ad.classList.add("clip");
            if (ad.scrollHeight > ad.clientHeight + 2) {
                const more = document.createElement("button");
                more.className = "more";
                more.textContent = "▾";
                more.setAttribute("aria-label", L.expand || "");
                ad.after(more);
            } else {
                ad.classList.remove("clip");
            }
        }
    }

    async function section(d) {
        const ms = await day(d);
        const s = document.createElement("section");
        s.className = "day";
        s.innerHTML = `<h2>${esc(days[d].label)}</h2>` + ms.map((_, j) => row(d, j, ms)).join("");
        return s;
    }

    let query = "", hits = null, total = 0, results = [];
    function textOf(ms, j) {
        const [, , who, html] = ms[j];
        const plain = html.replace(/<button class="sp">[^<]*<\/button>/g, "").replace(/<[^>]*>/g, "")
            .replace(/&(amp|lt|gt|quot|#39);/g, (m, e) => ({ amp: "&", lt: "<", gt: ">", quot: '"', "#39": "'" })[e]);
        return ((people[who] ? people[who][0] + " " : "") + plain).toLowerCase();
    }
    let searches = 0;
    async function search() {
        const run = ++searches;
        const q = $("q").value.trim().toLowerCase();
        let h = null, r = [], t = 0;
        if (q) {
            h = days.map(() => 0);
            for (let d = days.length - 1; d >= 0; d--) {
                const ms = await day(d);
                if (run !== searches) return;
                for (let j = ms.length - 1; j >= 0; j--) {
                    if (textOf(ms, j).includes(q)) { h[d]++; t++; r.push([d, j]); }
                }
            }
        }
        query = q; hits = h; results = r; total = t;
        if (place >= 0 && hits && !hits[place]) place = -1;
        focus = null;
        fromResults = false;
        update();
    }
    function mark(el) {
        if (!query) return;
        const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
        const nodes = [];
        while (walker.nextNode()) nodes.push(walker.currentNode);
        for (const n of nodes) {
            if (n.parentElement.closest(".t, h2, button")) continue;
            const text = n.nodeValue, low = text.toLowerCase();
            let i = low.indexOf(query);
            if (i < 0) continue;
            const parts = document.createDocumentFragment();
            let last = 0;
            while (i >= 0) {
                parts.append(text.slice(last, i));
                const m = document.createElement("mark");
                m.textContent = text.slice(i, i + query.length);
                parts.append(m);
                last = i + query.length;
                i = low.indexOf(query, last);
            }
            parts.append(text.slice(last));
            n.replaceWith(parts);
        }
    }

    let place = -1, focus = null, fromResults = false, sort = 0;
    let observer = null;
    // Bumped by each view; an older view's pending work stops.
    let views = 0;
    function whileNear(edge, more) {
        observer?.disconnect();
        const run = views;
        let busy = false;
        const near = () => { const r = edge.getBoundingClientRect(), v = view.getBoundingClientRect(); return r.bottom > v.top - 800 && r.top < v.bottom + 800; };
        const fill = async () => {
            if (busy) return;
            busy = true;
            for (let n = 0; n < 50 && run === views && near() && await more(); n++);
            busy = false;
        };
        observer = new IntersectionObserver((entries) => { if (entries.some((e) => e.isIntersecting)) fill(); }, { root: view, rootMargin: "800px 0px" });
        observer.observe(edge);
        fill();
    }

    async function showAll() {
        const run = ++views;
        view.replaceChildren();
        const top = document.createElement("div");
        view.append(top);
        let first = days.length;
        const earlier = async () => {
            if (first === 0) return false;
            const s = await section(--first);
            if (run !== views) return false;
            const height = view.scrollHeight, y = view.scrollTop;
            top.after(s);
            finish(s);
            view.scrollTop = y + view.scrollHeight - height;
            return true;
        };
        while (first > 0 && view.scrollHeight <= view.clientHeight * 2) if (!await earlier()) return;
        if (run !== views) return;
        view.scrollTop = view.scrollHeight;
        whileNear(top, earlier);
    }

    async function showDay(d) {
        const run = ++views;
        const s = await section(d);
        if (run !== views) return;
        view.replaceChildren(s);
        finish(s);
        mark(s);
        observer?.disconnect();
        const at = focus !== null ? s.querySelector(`[data-j="${focus}"]`) : query ? s.querySelector("mark") : null;
        if (at) {
            (at.closest(".m") || at).classList.toggle("focus", focus !== null);
            at.scrollIntoView({ block: "center" });
        } else {
            view.scrollTop = 0;
        }
    }

    function showResults() {
        const run = ++views;
        view.replaceChildren();
        if (!results.length) {
            view.innerHTML = `<p class="empty">${esc(L.none)}</p>`;
            return;
        }
        const list = document.createElement("div");
        const bottom = document.createElement("div");
        view.append(list, bottom);
        let shown = 0;
        whileNear(bottom, async () => {
            if (shown >= results.length) return false;
            const rows = [];
            for (const [d, j] of results.slice(shown, shown + 100)) rows.push(row(d, j, await day(d), true).replace('class="m ', 'tabindex="0" role="button" class="res m '));
            if (run !== views) return false;
            shown += 100;
            const box = document.createElement("div");
            box.innerHTML = rows.join("");
            list.append(box);
            finish(box);
            mark(box);
            return true;
        });
    }

    function renderDayList() {
        if (single) return;
        const order = days.map((_, i) => i);
        if (sort === 0) order.reverse();
        else if (sort === 1) order.sort((a, b) => days[b].size - days[a].size || b - a);
        else order.sort((a, b) => days[b].long - days[a].long || b - a);
        const item = (d, label, note) =>
            `<li><button data-d="${d}"${place === d ? ' aria-current="true"' : ""}><span>${esc(label)}</span><span class="n">${esc(note)}</span></button></li>`;
        let html = item(-1, L.all, query ? fmt(L.found, total) : "");
        for (const d of order) {
            if (query && !hits[d]) continue;
            html += item(d, days[d].label, query ? fmt(L.found, hits[d]) : sort === 1 ? days[d].sizeText : sort === 2 ? days[d].longText : "");
        }
        dayList.innerHTML = html;
    }

    function update() {
        renderDayList();
        resultsButton.hidden = !(fromResults && query);
        where.textContent = single ? D.title : place < 0 ? L.all : days[place].label;
        if (single) showDay(0);
        else if (place >= 0) showDay(place);
        else if (query) showResults();
        else showAll();
    }

    view.addEventListener("keydown", (e) => {
        if ((e.key === "Enter" || e.key === " ") && e.target.classList.contains("res")) { e.preventDefault(); e.target.click(); }
    });
    view.addEventListener("click", (e) => {
        const spoiler = e.target.closest("button.sp");
        if (spoiler) { spoiler.nextElementSibling.hidden = false; spoiler.remove(); return; }
        const more = e.target.closest("button.more");
        if (more) { more.previousElementSibling.classList.remove("clip"); more.remove(); return; }
        if (e.target.closest("a")) return;
        const result = e.target.closest(".res");
        if (result) {
            place = +result.dataset.d;
            focus = +result.dataset.j;
            fromResults = true;
            update();
        }
    });
    resultsButton.addEventListener("click", () => { place = -1; focus = null; fromResults = false; update(); });
    $("back").addEventListener("click", () => document.body.classList.add("drawer"));
    if (!single) {
        let timer = 0;
        $("q").addEventListener("input", () => { clearTimeout(timer); timer = setTimeout(search, 250); });
        $("sort").addEventListener("change", (e) => { sort = +e.target.value; renderDayList(); });
        dayList.addEventListener("click", (e) => {
            const b = e.target.closest("button[data-d]");
            if (!b) return;
            place = +b.dataset.d;
            focus = null;
            fromResults = false;
            document.body.classList.remove("drawer");
            update();
            dayList.querySelector(`[data-d="${place}"]`)?.focus();
        });
        dayList.addEventListener("keydown", (e) => {
            if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
            const buttons = [...dayList.querySelectorAll("button")];
            const next = buttons[buttons.indexOf(document.activeElement) + (e.key === "ArrowDown" ? 1 : -1)];
            if (next) { e.preventDefault(); next.click(); }
        });
        document.body.classList.add("drawer");
    }
    update();
})();

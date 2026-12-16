const MODES = ["blink", "side", "swipe", "highlight", "onion", "diff"];
const MASK_MODES = ["highlight", "diff"];
const VIEWS = ["compensated", "raw"];
// The same compensation as the server (image_comparison.rs): COMPENSATION_RADIUS, MIN_CLUSTER_PIXELS.
const COMPENSATION_RADIUS = 1;
const MIN_CLUSTER_PIXELS = 4;
const SIZES = { S: "260px", M: "380px", L: "560px", XL: "900px" };
const body = document.body;
const root = document.documentElement;
const visible = new Set();
const items = [...document.querySelectorAll("[data-name]")];
const comparison = document.querySelector(".cmp-root");

function remember(key, value) {
    try {
        localStorage.setItem(`data-storer-comparison-${key}`, value);
    } catch {}
}

function recall(key, fallback) {
    try {
        return localStorage.getItem(`data-storer-comparison-${key}`) ?? fallback;
    } catch {
        return fallback;
    }
}

function choose(attribute, value) {
    document.querySelectorAll(`[data-${attribute}-choice]`).forEach((button) => {
        button.classList.toggle("on", button.dataset[`${attribute}Choice`] === value);
    });
}

// Only what the user picked is remembered, so the defaults (blink, M) apply otherwise.
function setMode(mode, picked = false) {
    body.dataset.mode = MODES.includes(mode) ? mode : MODES[0];
    choose("mode", body.dataset.mode);
    if (picked) remember("view-mode", body.dataset.mode);
    visible.forEach(paint);
}

function setSize(size, picked = false) {
    const chosen = size in SIZES ? size : "M";
    root.style.setProperty("--w", SIZES[chosen]);
    choose("size", chosen);
    if (picked) remember("size", chosen);
}

// Images carry data-src and get their src only once shown, so a page downloads just the images on it.
function load(image) {
    if (image.dataset.src && !image.getAttribute("src")) image.src = image.dataset.src;
}

function pixelsOf(image, width, height) {
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext("2d", { willReadFrequently: true });
    context.drawImage(image, 0, 0);
    return context.getImageData(0, 0, width, height).data;
}

async function differenceOf(stack) {
    if (!stack.difference) {
        stack.difference = (async () => {
            const under = stack.querySelector("img.under");
            const over = stack.querySelector("img.over");
            [under, over].forEach((image) => {
                image.loading = "eager";
                load(image);
            });
            await Promise.all([under.decode(), over.decode()]);
            const width = over.naturalWidth;
            const height = over.naturalHeight;
            const before = pixelsOf(under, width, height);
            const after = pixelsOf(over, width, height);
            const tolerance = Number(stack.dataset.tolerance);
            const changed = new Uint8Array(width * height);
            for (let pixel = 0, channel = 0; pixel < changed.length; pixel++, channel += 4) {
                const delta = Math.max(
                    Math.abs(before[channel] - after[channel]),
                    Math.abs(before[channel + 1] - after[channel + 1]),
                    Math.abs(before[channel + 2] - after[channel + 2]),
                    Math.abs(before[channel + 3] - after[channel + 3]),
                );
                changed[pixel] = delta > tolerance ? 1 : 0;
            }
            const compensated = compensate(changed, before, after, width, height, tolerance);
            return { width, height, masks: { raw: changed, compensated }, after };
        })();
    }
    return stack.difference;
}

// Whether each channel of the pixel at `at` in `image` lies within the range of `other` around (x, y), widened by
// the tolerance.
function withinNeighbourhood(image, at, other, x, y, width, height, tolerance) {
    for (let channel = 0; channel < 4; channel++) {
        let low = 255;
        let high = 0;
        for (let ny = Math.max(0, y - COMPENSATION_RADIUS); ny <= Math.min(height - 1, y + COMPENSATION_RADIUS); ny++) {
            for (let nx = Math.max(0, x - COMPENSATION_RADIUS); nx <= Math.min(width - 1, x + COMPENSATION_RADIUS); nx++) {
                const value = other[(ny * width + nx) * 4 + channel];
                low = Math.min(low, value);
                high = Math.max(high, value);
            }
        }
        const value = image[at + channel];
        if (value < low - tolerance || value > high + tolerance) return false;
    }
    return true;
}

// The changed pixels that are not antialiasing, a sub-pixel shift or a line 1px thicker, without groups of fewer
// than MIN_CLUSTER_PIXELS pixels.
function compensate(changed, before, after, width, height, tolerance) {
    const kept = new Uint8Array(changed.length);
    for (let pixel = 0; pixel < changed.length; pixel++) {
        if (!changed[pixel]) continue;
        const x = pixel % width;
        const y = (pixel - x) / width;
        const at = pixel * 4;
        const explained =
            withinNeighbourhood(after, at, before, x, y, width, height, tolerance) &&
            withinNeighbourhood(before, at, after, x, y, width, height, tolerance);
        kept[pixel] = explained ? 0 : 1;
    }
    const seen = new Uint8Array(changed.length);
    for (let start = 0; start < kept.length; start++) {
        if (!kept[start] || seen[start]) continue;
        const cluster = [start];
        seen[start] = 1;
        for (let index = 0; index < cluster.length; index++) {
            const pixel = cluster[index];
            const x = pixel % width;
            const y = (pixel - x) / width;
            for (let dy = -1; dy <= 1; dy++) {
                for (let dx = -1; dx <= 1; dx++) {
                    const nx = x + dx;
                    const ny = y + dy;
                    if (nx < 0 || ny < 0 || nx >= width || ny >= height) continue;
                    const neighbour = ny * width + nx;
                    if (kept[neighbour] && !seen[neighbour]) {
                        seen[neighbour] = 1;
                        cluster.push(neighbour);
                    }
                }
            }
        }
        if (cluster.length < MIN_CLUSTER_PIXELS) cluster.forEach((pixel) => (kept[pixel] = 0));
    }
    return kept;
}

// highlight: changed pixels in red over the new image; diff: the same on a dimmed grey copy of the new image.
async function paint(stack) {
    const mode = body.dataset.mode;
    const view = comparison.dataset.view;
    const painted = `${mode} ${view}`;
    if (!MASK_MODES.includes(mode) || stack.dataset.painted === painted) return;
    const { width, height, masks, after } = await differenceOf(stack);
    if (body.dataset.mode !== mode || comparison.dataset.view !== view) return;
    const changed = masks[view];
    const canvas = stack.querySelector("canvas");
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext("2d");
    const output = context.createImageData(width, height);
    const pixels = output.data;
    for (let pixel = 0, channel = 0; pixel < changed.length; pixel++, channel += 4) {
        if (changed[pixel]) {
            pixels.set([255, 40, 40, mode === "diff" ? 255 : 210], channel);
        } else if (mode === "diff") {
            const grey = (after[channel] * 0.3 + after[channel + 1] * 0.59 + after[channel + 2] * 0.11) * 0.3;
            pixels.set([grey, grey, grey, 255], channel);
        }
    }
    context.putImageData(output, 0, 0);
    stack.dataset.painted = painted;
}

const observer = new IntersectionObserver(
    (entries) => {
        entries.forEach((entry) => {
            if (entry.isIntersecting) {
                visible.add(entry.target);
                paint(entry.target);
            } else {
                visible.delete(entry.target);
            }
        });
    },
    { rootMargin: "400px" },
);

document.querySelectorAll(".stack").forEach((stack) => {
    observer.observe(stack);
    stack.addEventListener("pointermove", (event) => {
        if (body.dataset.mode !== "swipe") return;
        const box = stack.getBoundingClientRect();
        stack.style.setProperty("--pos", `${((event.clientX - box.left) / box.width) * 100}%`);
    });
    stack.addEventListener("click", () => stack.classList.toggle("paused"));
});

const blinkSpeed = document.querySelector("#blink-speed");
const blinkLabel = document.querySelector("#blink-label");
let blinkTimer;

function setBlinkSpeed(milliseconds, picked = false) {
    const value = Math.min(2000, Math.max(200, Number(milliseconds) || 700));
    blinkSpeed.value = value;
    blinkLabel.textContent = `${(value / 1000).toFixed(1)} s`;
    if (picked) remember("blink-ms", value);
    clearInterval(blinkTimer);
    blinkTimer = setInterval(() => {
        if (body.dataset.mode !== "blink") return;
        document.querySelectorAll("[data-name]:not(.hidden) .stack:not(.paused)").forEach((stack) => {
            stack.classList.toggle("showing-before");
            const caption = stack.parentElement.querySelector(".stack-caption");
            caption.textContent = stack.classList.contains("showing-before") ? caption.dataset.before : caption.dataset.after;
        });
    }, value);
}

blinkSpeed.addEventListener("input", () => setBlinkSpeed(blinkSpeed.value, true));
document.querySelector("#swipe-split").addEventListener("input", (event) => {
    root.style.setProperty("--pos", `${event.target.value}%`);
    document.querySelectorAll(".stack").forEach((stack) => stack.style.removeProperty("--pos"));
});
document.querySelector("#onion-opacity").addEventListener("input", (event) => {
    root.style.setProperty("--alpha", `${event.target.value / 100}`);
});

const search = document.querySelector("#search");
const sort = document.querySelector("#sort");
const pageSize = document.querySelector("#page-size");
const advanced = document.querySelector("#advanced");
const boxes = document.querySelector("#boxes");
const groupChecks = [...document.querySelectorAll("[data-group-check]")];
const statuses = new Set([...document.querySelectorAll("[data-status-toggle].on")].map((button) => button.dataset.statusToggle));
const tagToggles = new Set([...document.querySelectorAll("[data-tag-toggle]")].map((button) => button.dataset.tagToggle));
const tags = new Set(tagToggles);
const filterSelects = [...document.querySelectorAll("[data-filter-key]")];
const itemFilters = new WeakMap(items.map((element) => [element, element.dataset.filters ? JSON.parse(element.dataset.filters) : {}]));
const motionToggle = document.querySelector("[data-motion-toggle]");
let page = 0;

function applyFilter(keepPage = false) {
    if (!keepPage) page = 0;
    const words = search.value.toLowerCase().split(/\s+/).filter(Boolean);
    const groups = new Set(groupChecks.filter((check) => check.checked).map((check) => check.dataset.groupCheck));
    // In the order on the page: the sort and the view reorder the cards, pages follow them.
    const matching = [...document.querySelectorAll("[data-name]")].filter((element) => {
        const name = element.dataset.name.toLowerCase();
        const own = element.dataset.tags.split(" ");
        return (
            (statuses.has(element.dataset.status) || (element.dataset.motion && motionToggle?.classList.contains("on"))) &&
            words.every((word) => name.includes(word)) &&
            filterSelects.every((select) => !select.value || itemFilters.get(element)[select.dataset.filterKey] === select.value) &&
            own.every((tag) => !tagToggles.has(tag) || tags.has(tag)) &&
            (element.dataset.group === "" || groups.has(element.dataset.group))
        );
    });
    const size = Number(pageSize.value) || matching.length || 1;
    const pages = Math.max(1, Math.ceil(matching.length / size));
    page = Math.min(page, pages - 1);
    const shown = new Set(matching.slice(page * size, (page + 1) * size));
    items.forEach((element) => {
        element.classList.toggle("hidden", !shown.has(element));
        if (shown.has(element)) element.querySelectorAll("img").forEach(load);
    });
    document.querySelectorAll("[data-section]").forEach((section) => {
        section.classList.toggle("hidden", !section.querySelector("[data-name]:not(.hidden)"));
    });
    const first = matching.length === 0 ? 0 : page * size + 1;
    const last = Math.min((page + 1) * size, matching.length);
    document.querySelectorAll(".page-info").forEach((info) => {
        info.textContent = `${first}-${last} of ${matching.length}`;
    });
    document.querySelectorAll("[data-page-step]").forEach((button) => {
        const target = page + Number(button.dataset.pageStep);
        button.disabled = target < 0 || target >= pages;
    });
    document.querySelector(".empty-page").classList.toggle("hidden", matching.length > 0);
    const label = document.querySelector("#groups-label");
    if (label) {
        label.textContent =
            groups.size === groupChecks.length ? "all" : groups.size === 0 ? "none" : `${groups.size} of ${groupChecks.length}`;
    }
}

const ORDERS = {
    change: (a, b) => Number(b.dataset.share) - Number(a.dataset.share) || a.dataset.label.localeCompare(b.dataset.label),
    name: (a, b) => a.dataset.label.localeCompare(b.dataset.label),
    group: (a, b) => a.dataset.group.localeCompare(b.dataset.group) || ORDERS.change(a, b),
};

function applySort(order, picked = false) {
    sort.value = order in ORDERS ? order : "change";
    if (picked) remember("sort", sort.value);
    document.querySelectorAll("[data-sortable]").forEach((container) => {
        [...container.children].sort(ORDERS[sort.value]).forEach((child) => container.appendChild(child));
    });
    applyFilter();
}

// The view is not remembered: each comparison opens in the view its sender chose.
function setView(view) {
    comparison.dataset.view = VIEWS.includes(view) ? view : VIEWS[0];
    choose("view", comparison.dataset.view);
    const suffix = comparison.dataset.view === "raw" ? "Raw" : "Compensated";
    items.forEach((element) => {
        if (element.dataset[`status${suffix}`] === undefined) return;
        element.dataset.status = element.dataset[`status${suffix}`];
        element.dataset.share = element.dataset[`share${suffix}`];
    });
    applySort(sort.value);
    visible.forEach(paint);
}

function setAdvanced(on, picked = false) {
    advanced.checked = on;
    body.classList.toggle("show-advanced", on);
    if (picked) remember("advanced", on ? "1" : "0");
}

function setBoxes(on, picked = false) {
    boxes.checked = on;
    body.classList.toggle("show-boxes", on);
    if (picked) remember("boxes", on ? "1" : "0");
}

document.querySelectorAll("[data-status-toggle]").forEach((button) =>
    button.addEventListener("click", () => {
        const status = button.dataset.statusToggle;
        statuses.has(status) ? statuses.delete(status) : statuses.add(status);
        button.classList.toggle("on", statuses.has(status));
        applyFilter();
    }),
);
motionToggle?.addEventListener("click", () => {
    motionToggle.classList.toggle("on");
    applyFilter();
});
document.querySelectorAll("[data-tag-toggle]").forEach((button) =>
    button.addEventListener("click", () => {
        const tag = button.dataset.tagToggle;
        tags.has(tag) ? tags.delete(tag) : tags.add(tag);
        button.classList.toggle("on", tags.has(tag));
        applyFilter();
    }),
);
filterSelects.forEach((select) => {
    const saved = recall(`filter-${select.dataset.filterKey}`, "");
    if ([...select.options].some((option) => option.value === saved)) select.value = saved;
    select.addEventListener("change", () => {
        remember(`filter-${select.dataset.filterKey}`, select.value);
        applyFilter();
    });
});
groupChecks.forEach((check) => check.addEventListener("change", () => applyFilter()));
document.querySelectorAll("[data-groups]").forEach((button) =>
    button.addEventListener("click", () => {
        groupChecks.forEach((check) => {
            check.checked =
                button.dataset.groups === "all" || (button.dataset.groups === "changed" && Number(check.dataset.changes) > 0);
        });
        applyFilter();
    }),
);
document.addEventListener("click", (event) => {
    document.querySelectorAll("details.menu[open]").forEach((menu) => {
        if (!menu.contains(event.target)) menu.removeAttribute("open");
    });
});
search.addEventListener("input", () => applyFilter());
sort.addEventListener("change", () => applySort(sort.value, true));
pageSize.addEventListener("change", () => {
    remember("page-size", pageSize.value);
    applyFilter();
});
advanced.addEventListener("change", () => setAdvanced(advanced.checked, true));
boxes.addEventListener("change", () => setBoxes(boxes.checked, true));
document.querySelectorAll("[data-page-step]").forEach((button) =>
    button.addEventListener("click", () => {
        page += Number(button.dataset.pageStep);
        applyFilter(true);
        document.querySelector(".cmp-toolbar").scrollIntoView({ block: "start" });
    }),
);
document.querySelectorAll("[data-mode-choice]").forEach((button) =>
    button.addEventListener("click", () => setMode(button.dataset.modeChoice, true)),
);
document.querySelectorAll("[data-view-choice]").forEach((button) =>
    button.addEventListener("click", () => setView(button.dataset.viewChoice)),
);
document.querySelectorAll("[data-size-choice]").forEach((button) =>
    button.addEventListener("click", () => setSize(button.dataset.sizeChoice, true)),
);
document.addEventListener("keydown", (event) => {
    if (event.target instanceof HTMLInputElement || event.target instanceof HTMLSelectElement) return;
    const index = Number(event.key) - 1;
    if (index >= 0 && index < MODES.length) setMode(MODES[index], true);
});

const savedPageSize = recall("page-size", "10");
pageSize.value = ["10", "25", "50", "0"].includes(savedPageSize) ? savedPageSize : "10";
setMode(recall("view-mode", MODES[0]));
setSize(recall("size", "M"));
setBlinkSpeed(recall("blink-ms", 700));
setAdvanced(recall("advanced", "0") === "1");
setBoxes(recall("boxes", "0") === "1");
sort.value = recall("sort", "change");
setView(comparison.dataset.view);

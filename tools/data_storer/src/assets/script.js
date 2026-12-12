const relative = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });
const units = [["year", 31536000], ["month", 2592000], ["week", 604800], ["day", 86400], ["hour", 3600], ["minute", 60]];

function ago(date) {
    const seconds = (date - Date.now()) / 1000;
    const [unit, size] = units.find(([, size]) => Math.abs(seconds) >= size) ?? ["second", 1];
    return relative.format(Math.round(seconds / size), unit);
}

document.querySelectorAll("time").forEach((element) => {
    const date = new Date(element.dateTime);
    const absolute = date.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
    if (element.dataset.relative !== undefined) {
        element.textContent = ago(date);
        element.title = absolute;
    } else {
        element.textContent = `${absolute} (${ago(date)})`;
    }
});

document.querySelectorAll("[data-origin]").forEach((element) => {
    element.textContent = element.textContent.replaceAll("ORIGIN", location.origin);
});

document.querySelectorAll("button[data-delete]").forEach((button) =>
    button.addEventListener("click", async () => {
        if (!confirm(button.dataset.confirm)) return;
        const response = await fetch(button.dataset.delete, { method: "DELETE" });
        if (!response.ok) {
            alert(await response.text());
            return;
        }
        location.href = button.dataset.after || location.href;
    }),
);

document.querySelectorAll("[data-tag-choice]").forEach((button) =>
    button.addEventListener("click", () => {
        const tag = button.dataset.tagChoice;
        document.querySelectorAll("[data-tag-choice]").forEach((other) => other.classList.toggle("on", other === button));
        document.querySelectorAll(".card[data-tags]").forEach((card) => {
            card.classList.toggle("hidden", tag !== "" && !card.dataset.tags.split(" ").includes(tag));
        });
    }),
);

const picked = () => [...document.querySelectorAll("input[data-pick]:checked")].map((box) => box.value);

function updatePick() {
    const ids = picked();
    document.querySelectorAll("button[data-compare]").forEach((button) => (button.disabled = ids.length !== 2));
    document.querySelectorAll("[data-pick-hint]").forEach((hint) => {
        hint.textContent = ids.length === 2 ? `${ids[0]} and ${ids[1]}` : `Select two snapshots (${ids.length} selected).`;
    });
}

document.querySelectorAll("input[data-pick]").forEach((box) => box.addEventListener("change", updatePick));

document.querySelectorAll("button[data-compare]").forEach((button) =>
    button.addEventListener("click", async () => {
        const [before, after] = picked();
        const response = await fetch(button.dataset.compare, {
            method: "POST",
            headers: { "content-type": "application/json" },
            body: JSON.stringify({ before, after }),
        });
        if (!response.ok) {
            alert(await response.text());
            return;
        }
        location.href = (await response.json()).url;
    }),
);

document.querySelectorAll("button[data-star]").forEach((button) =>
    button.addEventListener("click", async () => {
        const favourite = button.dataset.on !== "true";
        const response = await fetch(button.dataset.star, {
            method: "PUT",
            headers: { "content-type": "application/json" },
            body: JSON.stringify({ favourite }),
        });
        if (response.ok) location.reload();
        else alert(await response.text());
    }),
);

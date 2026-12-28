import { expect, type Page, test } from "@playwright/test";

// Every control is pressed, and its effect is looked at: on the page, and once more after
// the page is loaded again. The project for this file runs after all others, because
// "Clear completed" clears the entries of other tests too.

const entry = (page: Page, text: string) =>
	page.locator("#todo-list li", { hasText: text });
const box = (page: Page, text: string) =>
	entry(page, text).getByRole("checkbox");
const button = (page: Page, name: string) => page.getByRole("button", { name });
const notice = (page: Page) => page.getByRole("alert");

async function open(page: Page) {
	const feed = page.waitForResponse((r) => r.url().includes("/todos/api/feed"));
	await page.goto("/todos");
	await feed;
}

async function add(page: Page, text: string) {
	await page.getByRole("textbox").fill(text);
	await button(page, "Add").click();
	await expect(entry(page, text)).toBeVisible();
}

const unique = (text: string) =>
	`${text} ${Math.random().toString(36).slice(2, 8)}`;

test.describe.configure({ mode: "serial" });

test("the to-do page has no control that is not pressed here", async ({
	page,
}) => {
	await open(page);
	const text = unique("Counted");
	await add(page, text);
	await box(page, text).click();
	await expect(button(page, "Clear completed")).toBeVisible();

	const controls = await page
		.locator("a, button, input, select, textarea, [contenteditable]")
		.evaluateAll((all) =>
			all.map((e) => {
				const type = e.getAttribute("type");
				return e.tagName === "INPUT"
					? `${type ?? "text"} field`
					: e.textContent;
			}),
		);
	expect([...new Set(controls)].sort()).toEqual([
		"Add",
		"Clear completed",
		"Delete",
		"checkbox field",
		"ironstar",
		"text field",
	]);
});

test("ironstar leads to the first page, and that to the others", async ({
	page,
}) => {
	for (const [name, path] of [
		["To-do list", "/todos"],
		["Data", "/data"],
		["Runs", "/runs"],
	]) {
		await page.goto("/todos");
		await page.getByRole("link", { name: "ironstar" }).click();
		await expect(page).toHaveURL("/");
		await page.getByRole("link", { name }).click();
		await expect(page).toHaveURL(path);
	}
});

test("Add, by the button and by the Enter key", async ({ page }) => {
	await open(page);
	await add(page, unique("By button"));

	const text = unique("By Enter");
	await page.getByRole("textbox").fill(text);
	await page.getByRole("textbox").press("Enter");
	await expect(entry(page, text)).toBeVisible();
	await expect(page.getByRole("textbox")).toHaveValue("");

	await page.reload();
	await expect(entry(page, text)).toHaveCount(1);
});

test("Add pressed twice adds one entry", async ({ page }) => {
	await open(page);
	let sent = 0;
	// The answer comes late, so that the second press falls into the time before it.
	await page.route("**/todos/api", async (route) => {
		sent += 1;
		await new Promise((later) => setTimeout(later, 300));
		await route.continue();
	});
	const text = unique("Twice");
	await page.getByRole("textbox").fill(text);
	await page.getByRole("textbox").press("Enter");
	await page.getByRole("textbox").press("Enter");
	await expect(page.getByRole("textbox")).toHaveValue("");
	expect(sent).toBe(1);
	await expect(entry(page, text)).toHaveCount(1);
});

// The server gets the request and stores what it asks for; only its answer does not arrive.
// Whatever is sent afterwards goes through. The idempotency keys are noted in their order.
async function loseTheFirstAnswer(page: Page, path: string) {
	const keys: (string | undefined)[] = [];
	await page.route(path, async (route) => {
		keys.push(route.request().headers()["idempotency-key"]);
		if (keys.length > 1) return route.continue();
		await route.fetch();
		await route.abort();
	});
	return keys;
}

// The first request waits until `free` is called, and whatever is sent meanwhile goes through.
async function holdTheFirstRequest(page: Page, path: string) {
	const keys: (string | undefined)[] = [];
	const held = Promise.withResolvers<void>();
	await page.route(path, async (route) => {
		keys.push(route.request().headers()["idempotency-key"]);
		if (keys.length === 1) await held.promise;
		await route.continue();
	});
	return { keys, free: held.resolve };
}

test("Add sent again after a lost answer adds one entry", async ({ page }) => {
	await open(page);
	const keys = await loseTheFirstAnswer(page, "**/todos/api");
	const text = unique("Answer lost");
	await page.getByRole("textbox").fill(text);
	await button(page, "Add").click();

	// Datastar sends it again by itself, under the same key.
	await expect(page.getByRole("textbox")).toHaveValue("");
	expect(keys).toHaveLength(2);
	expect(keys[0]).toBeTruthy();
	expect(keys[1]).toBe(keys[0]);
	await expect(entry(page, text)).toHaveCount(1);
	await page.reload();
	await expect(entry(page, text)).toHaveCount(1);
});

test("the next entry goes out under the next key", async ({ page }) => {
	await open(page);
	const keys = await loseTheFirstAnswer(page, "**/todos/api");
	await add(page, unique("First"));
	// The entry stands there before the page has heard that it was added.
	await expect(page.getByRole("textbox")).toHaveValue("");
	const text = unique("Second");
	await add(page, text);
	expect(keys).toHaveLength(3);
	expect(keys[1]).toBe(keys[0]);
	expect(keys[2]).not.toBe(keys[0]);
	await page.reload();
	await expect(entry(page, text)).toHaveCount(1);
});

test("another text sent before the first is answered adds both", async ({
	page,
}) => {
	await open(page);
	const { keys, free } = await holdTheFirstRequest(page, "**/todos/api");
	const [first, second] = [unique("Bread"), unique("Milk")];
	await page.getByRole("textbox").fill(first);
	await page.getByRole("textbox").press("Enter");
	await page.getByRole("textbox").fill(second);
	await page.getByRole("textbox").press("Enter");

	// Each text has a key of its own, and the answer to the second leaves the field alone.
	await expect.poll(() => keys.length).toBe(2);
	expect(keys[1]).not.toBe(keys[0]);
	await expect(entry(page, second)).toHaveCount(1);
	free();
	await expect(entry(page, first)).toHaveCount(1);
	await expect(page.getByRole("textbox")).toHaveValue("");
	await expect(notice(page)).toBeHidden();
	await page.reload();
	await expect(entry(page, first)).toHaveCount(1);
	await expect(entry(page, second)).toHaveCount(1);
});

test("Start sent again after a lost answer asks for one run", async ({
	page,
}) => {
	await page.goto("/runs");
	const start = button(page, "Start");
	// The form is there once a dataset may be used: the check admits `days` before it starts
	// the server, and a server of one's own needs `first_table` run before.
	await expect(start).toBeVisible();
	const runs = page.locator("#runs li.cluster");
	const before = await runs.count();
	const keys = await loseTheFirstAnswer(page, "**/runs/api");
	await page.getByRole("spinbutton").fill("0");
	await start.click();

	await expect.poll(() => keys.length).toBe(2);
	expect(keys[0]).toBeTruthy();
	expect(keys[1]).toBe(keys[0]);
	await expect(runs).toHaveCount(before + 1);
	await page.reload();
	await expect(runs).toHaveCount(before + 1);
});

test("two Starts in a row, with another number, ask for two runs", async ({
	page,
}) => {
	await page.goto("/runs");
	const start = button(page, "Start");
	await expect(start).toBeVisible();
	const runs = page.locator("#runs li.cluster");
	const before = await runs.count();
	const { keys, free } = await holdTheFirstRequest(page, "**/runs/api");
	await page.getByRole("spinbutton").fill("0");
	await start.click();
	await page.getByRole("spinbutton").fill("1");
	await start.click();

	await expect.poll(() => keys.length).toBe(2);
	expect(keys[1]).not.toBe(keys[0]);
	free();
	await expect(runs).toHaveCount(before + 2);
	await expect(notice(page)).toBeHidden();
});

test("ticking an entry, and unticking it", async ({ page }) => {
	await open(page);
	const text = unique("Ticked");
	await add(page, text);

	await box(page, text).click();
	await expect(entry(page, text).locator(".completed")).toBeVisible();
	await page.reload();
	await expect(box(page, text)).toBeChecked();

	await box(page, text).click();
	await expect(entry(page, text).locator(".completed")).toHaveCount(0);
	await expect(box(page, text)).not.toBeChecked();
	await page.reload();
	await expect(box(page, text)).not.toBeChecked();

	await box(page, text).click();
	await expect(entry(page, text).locator(".completed")).toBeVisible();
	await expect(box(page, text)).toBeChecked();
});

test("a tick that the server refuses is taken back", async ({ page }) => {
	await open(page);
	const text = unique("Refused");
	await add(page, text);
	await page.route("**/todos/api/*/*complete", (route) =>
		route.fulfill({ status: 500 }),
	);
	await box(page, text).click();
	await expect(notice(page)).toContainText("error in the server");
	await expect(box(page, text)).not.toBeChecked();

	await page.unroute("**/todos/api/*/*complete");
	await box(page, text).click();
	await expect(entry(page, text).locator(".completed")).toBeVisible();
	await expect(box(page, text)).toBeChecked();

	await page.route("**/todos/api/*/*complete", (route) =>
		route.fulfill({ status: 500 }),
	);
	await box(page, text).click();
	await expect(notice(page)).toContainText("error in the server");
	await expect(box(page, text)).toBeChecked();
});

test("Delete", async ({ page }) => {
	await open(page);
	const [gone, kept] = [unique("Gone"), unique("Kept")];
	await add(page, gone);
	await add(page, kept);
	await entry(page, gone).getByRole("button", { name: "Delete" }).click();
	await expect(entry(page, gone)).toHaveCount(0);
	await page.reload();
	await expect(entry(page, kept)).toBeVisible();
	await expect(entry(page, gone)).toHaveCount(0);
});

test("Clear completed takes what is done and leaves the rest", async ({
	page,
}) => {
	await open(page);
	const [one, two, open_, reopened] = ["One", "Two", "Open", "Reopened"].map(
		unique,
	);
	for (const text of [one, two, open_, reopened]) await add(page, text);
	for (const text of [one, two, reopened]) {
		await box(page, text).click();
		await expect(entry(page, text).locator(".completed")).toBeVisible();
	}
	await box(page, reopened).click();
	await expect(entry(page, reopened).locator(".completed")).toHaveCount(0);

	await button(page, "Clear completed").click();
	await expect(entry(page, one)).toHaveCount(0);
	await expect(entry(page, two)).toHaveCount(0);
	await expect(button(page, "Clear completed")).toHaveCount(0);
	await page.reload();
	await expect(entry(page, open_)).toBeVisible();
	await expect(entry(page, reopened)).toBeVisible();
	await expect(entry(page, one)).toHaveCount(0);
});

test("what the server refuses is said on the page", async ({ page }) => {
	await open(page);
	await expect(notice(page)).toBeHidden();
	await page.getByRole("textbox").fill("   ");
	await button(page, "Add").click();
	await expect(notice(page)).toContainText("refused");
	await expect(page.getByRole("textbox")).toHaveValue("   ");

	await add(page, unique("Taken"));
	await expect(notice(page)).toBeHidden();
});

test("an error in the server is said, whichever control it was", async ({
	page,
}) => {
	await open(page);
	const text = unique("Failing");
	await add(page, text);
	await page.route("**/todos/api/**", (route) =>
		route.fulfill({ status: 500, json: { message: "broken" } }),
	);
	await entry(page, text).getByRole("button", { name: "Delete" }).click();
	await expect(notice(page)).toContainText("error in the server");
	await expect(entry(page, text)).toBeVisible();
});

test("whoever is signed out meanwhile is told so", async ({ page }) => {
	await open(page);
	const text = unique("Too late");
	await add(page, text);
	await page.route("**/todos/api/**", (route) => route.fulfill({ status: 401 }));
	await entry(page, text).getByRole("button", { name: "Delete" }).click();
	await expect(notice(page)).toContainText("You are signed out");
});

test("a lost connection is said, and that it is back", async ({ page }) => {
	await open(page);
	const text = unique("Unreachable");
	await add(page, text);
	await page.route("**/todos/api/**", (route) => route.abort());
	await entry(page, text).getByRole("button", { name: "Delete" }).click();
	await expect(notice(page)).toContainText("does not answer");

	await page.unroute("**/todos/api/**");
	await expect(entry(page, text)).toHaveCount(0);
	await expect(notice(page)).toBeHidden();
});

test("the chart page says when it gets no data", async ({ page }) => {
	await page.route("**/charts/api/**", (route) =>
		route.fulfill({ status: 503, json: { message: "off" } }),
	);
	await page.goto("/charts/days");
	await expect(notice(page)).toContainText("error in the server");
});

// Here the server itself answers, from the table `days` that was admitted before it started.
test("the chart page shows the table that the server has", async ({ page }) => {
	await page.goto("/charts/days");
	await expect(page.locator("ds-echarts svg")).toBeVisible();
	await expect(page.locator(".chart-error")).toBeHidden();
	await expect(page.locator(".chart-loading")).toBeHidden();
});

test("a bar of the chart, the only control of its page beside the way back", async ({ page }) => {
	const signals = {
		chartOption: {
			animation: false,
			aria: { enabled: true, label: { description: "Only: 7, said" } },
			grid: { left: 0, right: 0, top: 0, bottom: 0 },
			xAxis: { type: "category", data: ["Only"], show: false },
			yAxis: { type: "value", max: 7, show: false },
			series: [{ type: "bar", data: [7], barWidth: "100%" }],
		},
		loading: false,
	};
	await page.route("**/charts/api/**", (route) =>
		route.fulfill({
			contentType: "text/event-stream",
			body: `event: datastar-patch-signals\ndata: signals ${JSON.stringify(signals)}\n\n`,
		}),
	);
	await page.goto("/charts/days");
	await expect(page.locator("ds-echarts svg")).toBeVisible();
	await expect(page.locator("ds-echarts [aria-label]")).toHaveAttribute(
		"aria-label",
		"Only: 7, said",
	);
	await page.locator("ds-echarts").click();
	await expect(page.getByText("Only: 7")).toBeVisible();
	await expect(
		page.locator("a, button, input, select, textarea, [contenteditable]"),
	).toHaveText(["ironstar"]);
});

for (const colorScheme of ["light", "dark"] as const) {
	test(`the words of a chart can be read on a ${colorScheme} page`, async ({
		page,
	}) => {
		await page.emulateMedia({ colorScheme });
		const signals = {
			chartOption: { animation: false, title: { text: "Readable" } },
			loading: false,
		};
		await page.route("**/charts/api/**", (route) =>
			route.fulfill({
				contentType: "text/event-stream",
				body: `event: datastar-patch-signals\ndata: signals ${JSON.stringify(signals)}\n\n`,
			}),
		);
		await page.goto("/charts/days");
		const title = page.locator("ds-echarts svg text", { hasText: "Readable" });
		await expect(title).toBeVisible();
		// WCAG's contrast between the words and the page; 4.5 is its least for text.
		// Measured again until it holds: once, on Linux, the first measure was too low.
		const contrast = () => title.evaluate((text) => {
			const context = document.createElement("canvas").getContext("2d", {
				willReadFrequently: true,
			});
			if (!context) throw new Error("no canvas");
			const light = (color: string) => {
				context.fillStyle = color;
				context.fillRect(0, 0, 1, 1);
				const [r, g, b] = [...context.getImageData(0, 0, 1, 1).data].map(
					(value) => {
						const part = value / 255;
						return part <= 0.04045
							? part / 12.92
							: ((part + 0.055) / 1.055) ** 2.4;
					},
				);
				return 0.2126 * r + 0.7152 * g + 0.0722 * b;
			};
			// Only an element knows which color the name has on this page.
			const page = document.body.appendChild(document.createElement("div"));
			page.style.backgroundColor = "var(--color-surface)";
			const [low, high] = [
				light(getComputedStyle(text).fill),
				light(getComputedStyle(page).backgroundColor),
			].sort((a, b) => a - b);
			page.remove();
			return (high + 0.05) / (low + 0.05);
		});
		await expect.poll(contrast).toBeGreaterThan(4.5);
	});
}

import { createServer as httpServer, request, type ServerResponse } from "node:http";
import {
	type AddressInfo,
	connect,
	createServer,
	type Socket,
} from "node:net";
import { expect, type Page, test } from "@playwright/test";

/** Generate a short unique suffix for test item names. */
function uid(): string {
	return Math.random().toString(36).slice(2, 8);
}

test.describe("SSE connection lifecycle", () => {
	// Tests that create items name them with uid(), so a locator that filters by
	// text matches only the items of this run of the test. Items from earlier runs
	// and from other browser projects can therefore stay in the event store.

	test("establishes SSE connection on page load", async ({ page }) => {
		await page.goto("/todos");

		// Verify the SSE endpoint accepts connections
		const result = await page.evaluate(async () => {
			const controller = new AbortController();
			const timeout = setTimeout(() => controller.abort(), 5000);
			try {
				const response = await fetch("/todos/api/feed", {
					signal: controller.signal,
				});
				clearTimeout(timeout);
				return {
					ok: response.ok,
					status: response.status,
					contentType: response.headers.get("content-type"),
					error: null,
				};
			} catch (e) {
				clearTimeout(timeout);
				return {
					ok: false,
					status: 0,
					contentType: null,
					error: e instanceof Error ? e.message : String(e),
				};
			}
		});

		expect(result.ok).toBeTruthy();
		expect(result.status).toBe(200);
		expect(result.contentType).toContain("text/event-stream");
	});

	test("receives events through SSE stream", async ({ page }) => {
		await page.goto("/todos");
		const name = `SSEStreamTest ${uid()}`;

		// Create a todo and verify SSE delivers the event via DOM update
		const inputSelector = "#todo-app form input";
		const submitButtonSelector = '#todo-app form button[type="submit"]';
		const todoListSelector = "#todo-app ul";

		await page.fill(inputSelector, name);
		await page.click(submitButtonSelector);

		// Wait for the todo to appear in the DOM (evidence of SSE event reception)
		await expect(page.locator(todoListSelector)).toContainText(name, {
			timeout: 10000,
		});
	});

	// The browser reaches ironstar through a relay, which cuts every connection.
	test("the list is whole after a lost connection", async ({
		page,
		baseURL,
	}) => {
		const server = new URL(baseURL ?? "http://localhost:3000");
		const open = new Set<Socket>();
		let looks = 0;
		let numbered = 0;
		const relay = createServer((browser) => {
			const ironstar = connect(Number(server.port), server.hostname);
			for (const socket of [browser, ironstar]) {
				open.add(socket);
				socket.on("error", () => socket.destroy());
				socket.on("close", () => {
					open.delete(socket);
					browser.destroy();
					ironstar.destroy();
				});
			}
			browser.on("data", (data) => {
				if (data.includes("GET /todos/api/feed")) looks += 1;
			});
			ironstar.on("data", (data) => {
				if (/\nid: \d+\ndata: elements <footer id="todo-footer"/.test(data.toString()))
					numbered += 1;
			});
			browser.pipe(ironstar).pipe(browser);
		});
		await new Promise<void>((ready) => relay.listen(0, "localhost", ready));

		try {
			const { port } = relay.address() as AddressInfo;
			// In a debug build this channel loads the page again after a lost connection.
			await page.route(/\/reload/, (route) => route.abort());
			await page.goto(`http://localhost:${port}/todos`);
			const names = [`Lost ${uid()}`, `Lost ${uid()}`];
			for (const name of names) {
				await page.fill("#todo-app form input", name);
				await page.click('#todo-app form button[type="submit"]');
				await expect(page.locator("#todo-list")).toContainText(name);
			}

			// With entries already there, the page learns their place in the log, and names
			// it when it comes back. This test does not write after the reload, so the page
			// has to learn the place without a new event.
			numbered = 0;
			await page.reload();
			await expect.poll(() => numbered).toBeGreaterThan(0);

			const before = looks;
			const list = await page.locator("#todo-list").elementHandle();
			await list?.evaluate((ul) => ul.setAttribute("data-old", ""));
			for (const socket of open) socket.destroy();

			await expect.poll(() => looks, { timeout: 10000 }).toBe(before + 1);
			// Written anew by the feed, so the mark is gone.
			await expect(page.locator("#todo-list")).not.toHaveAttribute("data-old");
			for (const name of names) {
				await expect(page.locator("#todo-list li", { hasText: name })).toHaveCount(1);
			}
		} finally {
			for (const socket of open) socket.destroy();
			relay.close();
		}
	});

	test("handles connection interruption gracefully", async ({ page }) => {
		await page.goto("/todos");

		// Establish an SSE connection then abort it while a read is pending.
		// The test verifies that aborting an active SSE stream produces a
		// clean AbortError rather than hanging or corrupting state.
		const result = await page.evaluate(async () => {
			const controller = new AbortController();
			let connectionEstablished = false;
			let errorCaught = false;

			try {
				const response = await fetch("/todos/api/feed", {
					signal: controller.signal,
				});

				if (response.ok) {
					connectionEstablished = true;
				}

				if (response.body) {
					const reader = response.body.getReader();

					// Drain the first SSE data: the replay and any queued events.
					// When a chunk takes longer than 200ms, we take the buffered data
					// to be used up. The next read then waits for a new event.
					let drained = false;
					while (!drained) {
						const readResult = await Promise.race([
							reader.read().then((r) => ({ ...r, timedOut: false })),
							new Promise<{ done: boolean; timedOut: boolean }>((resolve) =>
								setTimeout(() => resolve({ done: false, timedOut: true }), 200),
							),
						]);
						if (readResult.done || readResult.timedOut) {
							drained = true;
						}
					}

					// Start a read that waits for the next event, and abort while it
					// is pending, so that the AbortError hits a read in progress.
					const pendingRead = reader.read();
					controller.abort();
					await pendingRead;
				}
			} catch (e) {
				if (
					e instanceof DOMException &&
					(e.name === "AbortError" || e.message.includes("abort"))
				) {
					errorCaught = true;
				}
			}

			return { connectionEstablished, errorCaught };
		});

		expect(result.connectionEstablished).toBeTruthy();
		expect(result.errorCaught).toBeTruthy();
	});

	test("connection stays open without events", async ({ page }) => {
		await page.goto("/todos");

		const result = await page.evaluate(async () => {
			const controller = new AbortController();
			const timeout = setTimeout(() => controller.abort(), 5000);
			let connectionAlive = false;

			try {
				const response = await fetch("/todos/api/feed", {
					signal: controller.signal,
				});
				if (response.ok && response.body) {
					const reader = response.body.getReader();

					// Try to read for 5 seconds
					const { done } = await reader.read();
					if (!done) {
						connectionAlive = true;
					}
				}
			} catch (e) {
				// AbortError is expected after timeout
				if (
					e instanceof DOMException &&
					(e.name === "AbortError" || e.message.includes("abort"))
				) {
					connectionAlive = true; // Still alive until we aborted
				}
			} finally {
				clearTimeout(timeout);
			}

			return { connectionAlive };
		});

		expect(result.connectionAlive).toBeTruthy();
	});
});

/** A proxy in front of ironstar, which answers in its place or ends its feeds. */
async function front(baseURL: string | undefined) {
	const { hostname, port } = new URL(baseURL ?? "http://localhost:3000");
	const feeds = new Set<ServerResponse>();
	const it = {
		url: "",
		/** What it answers to feeds and commands by itself. */
		status: 0,
		asked: 0,
		sent: 0,
		cut: () => {
			for (const feed of feeds) feed.destroy();
		},
		end: () => {
			for (const feed of feeds) feed.end();
		},
		close: () => {
			it.cut();
			server.close();
			server.closeAllConnections();
		},
	};
	const server = httpServer((asked, answer) => {
		// In a debug build this channel loads the page again after a lost connection.
		if (asked.url?.startsWith("/reload")) return answer.writeHead(204).end();
		const isFeed = asked.url?.includes("/api/feed");
		const isCommand = asked.method === "POST";
		if (isFeed) it.asked += 1;
		if (isCommand) it.sent += 1;
		if (it.status && (isFeed || isCommand))
			return answer.writeHead(it.status).end();
		const { url: path, method, headers } = asked;
		const passed = request({ hostname, port, path, method, headers }, (got) => {
			answer.writeHead(got.statusCode ?? 502, got.headers);
			got.on("error", () => answer.destroy());
			if (isFeed) feeds.add(answer);
			answer.on("close", () => {
				feeds.delete(answer);
				passed.destroy();
			});
			got.pipe(answer);
		});
		passed.on("error", () => answer.destroy());
		asked.pipe(passed);
	});
	await new Promise<void>((ready) => server.listen(0, "localhost", ready));
	it.url = `http://localhost:${(server.address() as AddressInfo).port}`;
	return it;
}

// The clock of the page stands still here, and the tests move it, so no wait takes its time.
test.describe("a page whose feed ends", () => {
	let proxy: Awaited<ReturnType<typeof front>>;
	test.beforeEach(async ({ baseURL }) => {
		proxy = await front(baseURL);
	});
	test.afterEach(() => proxy.close());

	const notice = (page: Page) => page.getByRole("alert");
	const LOST = "The server does not answer. Trying again.";

	async function open(page: Page, path: string) {
		await page.clock.install({ time: 0 });
		await page.addInitScript(() => {
			Object.assign(window, { retries: 0 });
			document.addEventListener("datastar-fetch", (event) => {
				if ((event as CustomEvent).detail.type === "retrying")
					Object.assign(window, { retries: Reflect.get(window, "retries") + 1 });
			});
		});
		await page.goto(proxy.url + path);
		await page.clock.pauseAt(3_600_000);
		await expect.poll(() => proxy.asked).toBe(1);
	}

	/** How often Datastar has set its timer for a further attempt. */
	const retries = (page: Page) =>
		page.evaluate(() => Reflect.get(window, "retries"));

	/** Writes past the proxy, as another page does. */
	async function write(page: Page, baseURL: string | undefined) {
		const text = `Meanwhile ${uid()}`;
		const answer = await page.request.post(`${baseURL}/todos/api`, {
			data: { text },
		});
		expect(answer.ok()).toBeTruthy();
		return page.locator("#todo-list li", { hasText: text });
	}

	test("comes back more often than Datastar does by itself", async ({
		page,
		baseURL,
	}) => {
		await open(page, "/todos");
		await expect(await write(page, baseURL)).toBeVisible();
		for (let lost = 1; lost <= 25; lost++) {
			proxy.cut();
			await expect(notice(page)).toHaveText(LOST);
			await page.clock.runFor(30_000);
			await expect.poll(() => proxy.asked).toBe(1 + lost);
			await expect(notice(page)).toBeHidden();
		}
		await expect(await write(page, baseURL)).toBeVisible();
	});

	test("comes back after an end without an error", async ({
		page,
		baseURL,
	}) => {
		await open(page, "/todos");
		await expect(await write(page, baseURL)).toBeVisible();
		proxy.end();
		await expect(notice(page)).toHaveText(LOST);
		const written = await write(page, baseURL);
		await page.clock.runFor(1000);
		await expect(written).toBeVisible();
		await expect(notice(page)).toBeHidden();
	});

	for (const [status, path] of [
		[502, "/todos"],
		[503, "/runs"],
	] as const) {
		test(`${path} waits longer and longer while a proxy answers ${status}`, async ({
			page,
			baseURL,
		}) => {
			await open(page, path);
			proxy.status = status;
			proxy.cut();
			const waits = [1, 2, 4, 8, 16, 30, 30, 30, 30, 30, 30, 30];
			for (const [before, seconds] of waits.entries()) {
				await expect.poll(() => retries(page)).toBe(before + 1);
				await expect(notice(page)).toHaveText(LOST);
				await page.clock.runFor(seconds * 1000 - 1);
				expect(proxy.asked).toBe(1 + before);
				await page.clock.runFor(1);
				await expect.poll(() => proxy.asked).toBe(2 + before);
			}
			await expect.poll(() => retries(page)).toBe(waits.length + 1);

			const written = await write(page, baseURL);
			proxy.status = 0;
			await page.clock.runFor(30_000);
			await expect(notice(page)).toBeHidden();
			if (path !== "/todos") return;
			await expect(written).toBeVisible();

			// The connection has worked, so the waits begin anew. What is written now comes
			// after everything the feed began with.
			await expect(await write(page, baseURL)).toBeVisible();
			proxy.cut();
			await expect(notice(page)).toHaveText(LOST);
			const asked = proxy.asked;
			await page.clock.runFor(1000);
			await expect.poll(() => proxy.asked).toBe(asked + 1);
		});
	}

	test("says that the session has ended, and asks no more", async ({
		page,
	}) => {
		await open(page, "/todos");
		proxy.status = 401;
		proxy.cut();
		await expect(notice(page)).toHaveText(LOST);
		await page.clock.runFor(1000);
		await expect.poll(() => proxy.asked).toBe(2);
		// The page stops Datastar in the next turn, and here only the test moves the clock.
		await expect
			.poll(async () => {
				await page.clock.runFor(1);
				return notice(page).textContent();
			})
			.toContain("You are signed out");
		await page.clock.runFor(300_000);
		expect(proxy.asked).toBe(2);
		await expect(notice(page)).toContainText("You are signed out");
	});

	test("does not send a command again", async ({ page }) => {
		await open(page, "/todos");
		proxy.status = 502;
		proxy.cut();
		await expect(notice(page)).toHaveText(LOST);
		await page.fill("#todo-app form input", `Once ${uid()}`);
		await page.click('#todo-app form button[type="submit"]');
		await expect.poll(() => proxy.sent).toBe(1);
		// What became of the command is said when the server is there again.
		await expect(notice(page)).toHaveText(LOST);
		await page.clock.runFor(1000);
		await expect.poll(() => retries(page)).toBe(2);
		proxy.status = 0;
		await page.clock.runFor(300_000);
		await expect(notice(page)).toContainText("error in the server");
		expect(proxy.sent).toBe(1);
	});
});

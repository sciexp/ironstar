import {
	type AddressInfo,
	connect,
	createServer,
	type Socket,
} from "node:net";
import { expect, test } from "@playwright/test";

/** Generate a short unique suffix for test item names. */
function uid(): string {
	return Math.random().toString(36).slice(2, 8);
}

test.describe("SSE connection lifecycle", () => {
	// Tests that create items use uid() to generate unique names, preventing
	// locator collisions across parallel browser projects and prior test runs.
	// No event store purge is needed because text-filtered locators match
	// only items created by this specific test invocation.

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
			// it when it comes back. Nothing new has been written then.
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

					// Drain initial SSE data (replay + any queued events).
					// Read chunks until one takes longer than 200ms, indicating
					// we've exhausted the buffered data and the next read will
					// block waiting for a new SSE event.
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

					// Now start a read that will block on the next event, then
					// abort while it is pending. This ensures the AbortError
					// fires on an in-progress read.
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

		// Verify the connection can stay open for several seconds even without data events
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

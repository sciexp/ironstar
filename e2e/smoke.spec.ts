import { expect, type Page, test } from "@playwright/test";

test.describe("Health endpoints", () => {
	test("GET /health returns JSON with status", async ({ request }) => {
		const response = await request.get("/health");
		expect(response.ok()).toBeTruthy();
		expect(response.headers()["content-type"]).toContain("application/json");
		const body = await response.json();
		expect(body).toHaveProperty("status");
		expect(body).toHaveProperty("checks");
	});

	test("GET /health/ready returns 200", async ({ request }) => {
		const response = await request.get("/health/ready");
		expect(response.ok()).toBeTruthy();
	});

	test("GET /health/live returns 200", async ({ request }) => {
		const response = await request.get("/health/live");
		expect(response.ok()).toBeTruthy();
	});
});

test.describe("Todo page", () => {
	test("homepage loads at /todos with correct structure", async ({ page }) => {
		const response = await page.goto("/todos");
		expect(response?.status()).toBe(200);

		// Verify the page has the expected HTML structure
		await expect(page.locator("h1")).toHaveText("To-do list");
		await expect(page.locator("#todo-app")).toBeVisible();
	});

	test("no application console errors on page load", async ({ page }) => {
		const errors: string[] = [];
		page.on("console", (msg) => {
			if (msg.type() === "error") {
				const text = msg.text();
				// Filter out expected errors when the frontend build pipeline
				// has not run. These are static asset loading errors, not
				// application logic errors.
				if (
					text.includes("Failed to load resource") ||
					text.includes("disallowed MIME type") ||
					text.includes("Loading module from")
				) {
					return;
				}
				errors.push(text);
			}
		});

		await page.goto("/todos");
		// domcontentloaded suffices; networkidle is incompatible with SSE connections
		await page.waitForLoadState("domcontentloaded");

		expect(errors).toEqual([]);
	});

	test("SSE feed endpoint accepts connection", async ({ page }) => {
		// Navigate first so fetch runs in the correct origin context
		await page.goto("/todos");

		// Verify the SSE endpoint responds with the correct content type.
		// We use page.evaluate with fetch + AbortController because SSE
		// streams are long-lived and would timeout with request.get().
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

	test("todo form is present and interactive", async ({ page }) => {
		await page.goto("/todos");

		// Verify the add-todo form elements exist
		const form = page.locator("#todo-app form");
		await expect(form).toBeVisible();

		// Verify the input field exists
		const input = form.locator("input");
		await expect(input).toBeVisible();

		// Verify the submit button exists
		const button = form.locator('button[type="submit"]');
		await expect(button).toBeVisible();
		await expect(button).toHaveText("Add");
	});
});

/** The server brings in its datasets while it answers, and an open page loads itself anew when its
 * dataset is there. Until then a click could be lost. */
async function figures(page: Page, many: number) {
	await expect(page.locator("figure")).toHaveCount(many, { timeout: 30_000 });
}

test.describe("Navigation", () => {
	test("charts page loads at /charts/days", async ({ page }) => {
		const response = await page.goto("/charts/days");
		expect(response?.status()).toBe(200);
	});

	test("the dashboard draws every figure at /dashboard", async ({ page }) => {
		const errors: string[] = [];
		page.on("pageerror", (error) => errors.push(error.message));
		await page.goto("/");
		await page.getByRole("link", { name: "Dashboard" }).click();
		await expect(page).toHaveURL(/\/dashboard$/);
		await figures(page, 21);
		// ECharts gives the drawing the words for who does not see it.
		await expect(
			page.locator('figure [aria-label*="rotifers (animals/ml) from"]'),
		).toHaveCount(21);
		await expect(page.locator("figure svg")).toHaveCount(21);
		await expect(page.getByText("CC BY 4.0").first()).toBeVisible();
		expect(errors).toEqual([]);
	});

	test("the pairs of algae draw every figure at /dashboard/pairs", async ({
		page,
	}) => {
		const errors: string[] = [];
		page.on("pageerror", (error) => errors.push(error.message));
		await page.goto("/dashboard");
		await figures(page, 21);
		await page.getByRole("link", { name: "eight green algae" }).click();
		await expect(page).toHaveURL(/\/dashboard\/pairs$/);
		await figures(page, 37);
		await expect(
			page.locator('figure [aria-label*="cells (cells/ml) from"]'),
		).toHaveCount(37);
		await expect(page.locator("figure svg")).toHaveCount(37);
		await expect(page.getByText("CC0 1.0").first()).toBeVisible();
		await page.getByRole("link", { name: "predator and prey" }).click();
		await expect(page).toHaveURL(/\/dashboard$/);
		expect(errors).toEqual([]);
	});

	test("the disturbances draw every figure at /dashboard/disturbed", async ({
		page,
	}) => {
		const errors: string[] = [];
		page.on("pageerror", (error) => errors.push(error.message));
		await page.goto("/dashboard");
		await figures(page, 21);
		await page.getByRole("link", { name: "under disturbance" }).click();
		await expect(page).toHaveURL(/\/dashboard\/disturbed$/);
		await figures(page, 3);
		await expect(
			page.locator('figure [aria-label*="cells (cells/ml) from"]'),
		).toHaveCount(3);
		await expect(page.locator("figure svg")).toHaveCount(3);
		await expect(
			page.getByRole("heading", { name: "What was corrected" }),
		).toBeVisible();
		await page.getByRole("link", { name: "eight green algae" }).click();
		await expect(page).toHaveURL(/\/dashboard\/pairs$/);
		expect(errors).toEqual([]);
	});
});

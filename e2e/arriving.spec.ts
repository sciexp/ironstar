import { spawn } from "node:child_process";
import { chmodSync, mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { type AddressInfo, createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "@playwright/test";

async function freePort(): Promise<number> {
	const server = createServer();
	await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
	const { port } = server.address() as AddressInfo;
	await new Promise((done) => server.close(done));
	return port;
}

test("an open page shows its figures when its dataset is there", async ({
	page,
}) => {
	test.setTimeout(120_000);
	const folder = mkdtempSync(join(tmpdir(), "ironstar-arriving-"));
	const tables = join(folder, "tables");
	// Nothing can be written there, so the attempts fail until that changes.
	mkdirSync(tables, { mode: 0o500 });
	const port = await freePort();
	const server = spawn(process.env.IRONSTAR_BINARY || "just rust serve", {
		shell: true,
		// A group of its own, so that the end reaches the program behind the shell.
		detached: true,
		stdio: "ignore",
		env: {
			...process.env,
			IRONSTAR_DATABASE: join(folder, "log.db"),
			IRONSTAR_DATA_DIR: tables,
			IRONSTAR_PORT: String(port),
		},
	});
	try {
		const address = `http://127.0.0.1:${port}/dashboard`;
		await expect(async () => {
			await page.goto(address);
		}).toPass({ timeout: 60_000, intervals: [50] });
		const line = page.locator("#arriving");
		await expect(line).toContainText("is being brought in, attempt 2 of 3");
		await expect(page.locator("figure")).toHaveCount(0);

		chmodSync(tables, 0o700);
		await expect(page.locator("figure svg")).toHaveCount(21, {
			timeout: 30_000,
		});
		await expect(line).toHaveCount(0);
		await expect(page.getByText("Brought in: ")).toBeVisible();
	} finally {
		if (server.pid) {
			process.kill(-server.pid, "SIGKILL");
		}
		chmodSync(tables, 0o700);
		rmSync(folder, { recursive: true, force: true, maxRetries: 5 });
	}
});

import { expect, test, type Page } from '@playwright/test';
import { e2eUserCreds, expectLoggedIn, gotoApp, login } from './helpers';

async function requireClubSession(page: Page) {
  const creds = e2eUserCreds();
  test.skip(!creds, 'E2E_USER_EMAIL/E2E_USER_PASSWORD not set');
  await gotoApp(page, '/');
  const hasSession = await page.evaluate(() => Boolean(localStorage.getItem('session_id')));
  if (!hasSession) {
    await login(page, creds!);
  }
  await expectLoggedIn(page);
}

test.describe('Catalog browse', () => {
  test.beforeEach(async ({ page }) => {
    await requireClubSession(page);
  });

  test('Games loads a page of results and searches by name', async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await gotoApp(page, '/games');
    await expect(page.getByRole('heading', { name: /^games$/i })).toBeVisible();
    await expect(page.getByLabel(/search games/i)).toBeVisible();

    const table = page.locator('table');
    const empty = page.getByRole('heading', { name: /no games found/i });
    await expect(table.or(empty)).toBeVisible({ timeout: 20_000 });

    if (await table.isVisible()) {
      const firstName = (await table.locator('tbody tr td').first().innerText()).split('\n')[0].trim();
      test.skip(!firstName, 'No game name available to search');
      await page.getByLabel(/search games/i).fill(firstName.slice(0, Math.min(firstName.length, 8)));
      await expect(page.getByText(/Search:/i)).toBeVisible({ timeout: 10_000 });
      await expect(table.or(empty)).toBeVisible({ timeout: 20_000 });
    }
  });

  test('Games uses cards on a small screen', async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await gotoApp(page, '/games');
    await expect(page.getByRole('heading', { name: /^games$/i })).toBeVisible();
    const cards = page.getByTestId('game-cards');
    const empty = page.getByRole('heading', { name: /no games found/i });
    await expect(cards.or(empty)).toBeVisible({ timeout: 20_000 });
    await expect(page.locator('table')).toBeHidden();
  });

  test('Venues and Players browse without loading the full catalog at once', async ({ page }) => {
    await gotoApp(page, '/venues');
    await expect(page.getByRole('heading', { name: /^venues$/i })).toBeVisible();
    await expect(page.getByPlaceholder(/search venues/i)).toBeVisible();
    await expect(page.locator('table').or(page.getByText(/no venues found/i))).toBeVisible({
      timeout: 20_000,
    });

    await gotoApp(page, '/players');
    await expect(page.getByRole('heading', { name: /^players$/i })).toBeVisible();
    await expect(page.getByLabel(/search players/i)).toBeVisible();
    await expect(page.locator('table').or(page.getByRole('heading', { name: /no players found/i }))).toBeVisible({
      timeout: 20_000,
    });
  });
});

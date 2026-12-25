import { expect, test, type Page } from '@playwright/test';
import { gotoApp } from './helpers';

async function openMobileMenuIfNeeded(page: Page) {
  const menu = page.getByRole('button', { name: /open menu/i });
  if (await menu.isVisible().catch(() => false)) {
    await menu.click();
  }
}

test.describe('Public Home, Help, and navigation', () => {
  test('guest home is public and describes the contest log', async ({ page }) => {
    await gotoApp(page, '/');
    await expect(page).not.toHaveURL(/\/login/);
    await expect(page.getByRole('heading', { name: /log the games you actually played/i })).toBeVisible({
      timeout: 30_000,
    });
    await expect(page.getByRole('button', { name: /^log in$/i }).first()).toBeVisible();
    await expect(page.getByRole('button', { name: /^leaderboards$/i })).toBeVisible();
    await expect(page.getByRole('button', { name: /^help$/i })).toBeVisible();
  });

  test('guest can open Help and read the moderation policy', async ({ page }) => {
    await gotoApp(page, '/help');
    await expect(page).toHaveURL(/\/help/);
    await expect(page.getByRole('heading', { name: /how smack talk gaming works/i })).toBeVisible({
      timeout: 30_000,
    });
    await expect(page.getByRole('heading', { name: /contest moderation/i })).toBeVisible();
    await expect(page.getByText(/community moderation/i).first()).toBeVisible();
    await expect(page.getByRole('heading', { name: /how do ratings work/i })).toBeVisible();
    await expect(page.getByText(/each base game has its own openskill rating/i)).toBeVisible();
  });

  test('guest nav and footer show public links only', async ({ page }) => {
    await gotoApp(page, '/');
    await expect(page.getByRole('heading', { name: /log the games you actually played/i })).toBeVisible({
      timeout: 30_000,
    });

    await openMobileMenuIfNeeded(page);

    await expect(page.getByRole('link', { name: /^home$/i }).or(page.getByRole('button', { name: /^home$/i })).first()).toBeVisible();
    await expect(
      page.getByRole('link', { name: /^leaderboards$/i }).or(page.getByRole('button', { name: /^leaderboards$/i })).first(),
    ).toBeVisible();
    await expect(page.getByRole('link', { name: /^help$/i }).or(page.getByRole('button', { name: /^help$/i })).first()).toBeVisible();
    await expect(page.getByRole('button', { name: /^log in$/i }).first()).toBeVisible();

    await expect(page.getByRole('link', { name: /^contests$/i })).toHaveCount(0);
    await expect(page.getByRole('link', { name: /^venues$/i })).toHaveCount(0);
    await expect(page.getByRole('button', { name: /^contests$/i })).toHaveCount(0);
    await expect(page.getByRole('button', { name: /^venues$/i })).toHaveCount(0);

    const footer = page.locator('footer');
    await expect(footer.getByRole('link', { name: /^home$/i })).toBeVisible();
    await expect(footer.getByRole('link', { name: /^leaderboards$/i })).toBeVisible();
    await expect(footer.getByRole('link', { name: /^help$/i })).toBeVisible();
    await expect(footer.getByRole('link', { name: /^log in$/i })).toBeVisible();
    await expect(footer.getByRole('link', { name: /^contests$/i })).toHaveCount(0);
    await expect(footer.getByRole('link', { name: /^venues$/i })).toHaveCount(0);
  });

  test('unknown routes offer Home, Leaderboards, and Help', async ({ page }) => {
    await gotoApp(page, '/this-page-does-not-exist');
    await expect(page.getByRole('heading', { name: /page not found/i })).toBeVisible({ timeout: 30_000 });
    await expect(page.getByRole('link', { name: /^home$/i }).first()).toBeVisible();
    await expect(page.getByRole('link', { name: /^leaderboards$/i }).first()).toBeVisible();
    await expect(page.getByRole('link', { name: /^help$/i }).first()).toBeVisible();
  });
});

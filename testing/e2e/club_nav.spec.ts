import { expect, test, type Page } from '@playwright/test';
import {
  bearerAuth,
  e2eApiBase,
  e2eUserCreds,
  expectLoggedIn,
  gotoApp,
  login,
  storedSessionId,
} from './helpers';

function recordKey(id: string | undefined | null): string {
  if (!id) return '';
  return id.split('/').pop() || id;
}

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

function searchItems(body: unknown): Record<string, unknown>[] {
  if (Array.isArray(body)) {
    return body as Record<string, unknown>[];
  }
  if (body && typeof body === 'object' && Array.isArray((body as { items?: unknown[] }).items)) {
    return (body as { items: Record<string, unknown>[] }).items;
  }
  return [];
}

function contestHasParticipantLinks(contest: Record<string, unknown>): boolean {
  const outcomes = Array.isArray(contest.outcomes) ? contest.outcomes : [];
  return outcomes.some((outcome) => {
    if (!outcome || typeof outcome !== 'object') return false;
    const playerId = String(
      (outcome as { player_id?: unknown; playerId?: unknown }).player_id ||
        (outcome as { playerId?: unknown }).playerId ||
        '',
    );
    return recordKey(playerId).length > 0;
  });
}

async function searchContests(page: Page, path: string): Promise<Record<string, unknown>[]> {
  const session_id = await storedSessionId(page);
  const res = await page.request.get(`${e2eApiBase()}${path}`, {
    headers: bearerAuth(session_id),
  });
  if (!res.ok()) return [];
  return searchItems(await res.json());
}

async function firstSearchItem(
  page: Page,
  path: string,
): Promise<Record<string, unknown> | null> {
  return (await searchContests(page, path))[0] ?? null;
}

async function firstContestWithParticipants(page: Page): Promise<Record<string, unknown> | null> {
  const contests = await searchContests(
    page,
    '/api/contests/search?scope=all&page=1&page_size=50&sort_by=start&sort_dir=desc',
  );
  return contests.find(contestHasParticipantLinks) ?? null;
}

test.describe('Signed-in club navigation', () => {
  test.beforeEach(async ({ page }) => {
    await requireClubSession(page);
  });

  test('desktop nav includes club pages and hides Start on the website', async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await gotoApp(page, '/');
    await expectLoggedIn(page);

    for (const name of ['Home', 'Contests', 'Games', 'Players', 'Venues', 'Leaderboards', 'Statistics', 'Help']) {
      await expect(page.getByRole('link', { name: new RegExp(`^${name}$`, 'i') }).first()).toBeVisible();
    }
    await expect(page.locator('nav').getByRole('button', { name: /^record contest$/i })).toBeVisible();
    await expect(page.locator('nav').getByRole('button', { name: /^logout$/i })).toBeVisible();
    await expect(page.locator('nav').getByRole('button', { name: /^start$/i })).toHaveCount(0);
  });

  test('Home Record contest opens the contest form', async ({ page }) => {
    await gotoApp(page, '/');
    await page.getByRole('button', { name: /^record contest$/i }).first().click();
    await expect(page).toHaveURL(/\/contest\/create/, { timeout: 20_000 });
    await expect(page.getByRole('heading', { name: /record contest/i })).toBeVisible();
  });

  test('contest details link participants and return to contests', async ({ page }) => {
    const contest = await firstContestWithParticipants(page);
    test.skip(!contest, 'No contest with participants available');

    const contestId = recordKey(String(contest!._id || contest!.id || ''));
    test.skip(!contestId, 'Contest id missing');

    await gotoApp(page, `/contest/${contestId}`);
    await expect(page.getByRole('button', { name: /back to contests/i })).toBeVisible({ timeout: 30_000 });

    const participant = page.locator('table a[href*="/player/"]').first();
    await expect(participant).toBeVisible({ timeout: 30_000 });
    await participant.click();
    await expect(page).toHaveURL(/\/player\//, { timeout: 20_000 });
    await expect(page.getByRole('link', { name: /back to players/i })).toBeVisible({ timeout: 30_000 });

    await gotoApp(page, `/contest/${contestId}`);
    await page.getByRole('button', { name: /back to contests/i }).click();
    await expect(page).toHaveURL(/\/contests/, { timeout: 20_000 });
  });

  test('game and venue details expose consistent back paths', async ({ page }) => {
    const contest = await firstSearchItem(
      page,
      '/api/contests/search?scope=all&page=1&page_size=1&sort_by=start&sort_dir=desc',
    );
    const games = Array.isArray(contest?.games) ? (contest!.games as Array<Record<string, unknown>>) : [];
    const venue = contest?.venue && typeof contest.venue === 'object' ? (contest.venue as Record<string, unknown>) : null;
    const gameId = recordKey(String(games[0]?._id || games[0]?.id || ''));
    const venueId = recordKey(String(venue?._id || venue?.id || ''));

    test.skip(!gameId && !venueId, 'No game or venue available from contest search');

    if (gameId) {
      await gotoApp(page, `/game/${gameId}`);
      await expect(page.getByRole('button', { name: /back to games/i })).toBeVisible({ timeout: 30_000 });
      await page.getByRole('button', { name: /back to games/i }).click();
      await expect(page).toHaveURL(/\/games/, { timeout: 20_000 });
    }

    if (venueId) {
      await gotoApp(page, `/venue/${venueId}`);
      await expect(page.getByRole('button', { name: /back to venues/i })).toBeVisible({ timeout: 30_000 });
      await page.getByRole('button', { name: /back to venues/i }).click();
      await expect(page).toHaveURL(/\/venues/, { timeout: 20_000 });
    }
  });

  test('Statistics Games tab searches by name', async ({ page }) => {
    await gotoApp(page, '/analytics');
    await expect(page.getByRole('heading', { name: /analytics statistics/i })).toBeVisible({ timeout: 30_000 });
    await page.getByRole('button', { name: /^games$/i }).click();
    await expect(page.getByPlaceholder(/search games by name/i)).toBeVisible({ timeout: 20_000 });
    await expect(page.getByText(/search for a game by name to view analytics/i)).toBeVisible();
    await expect(page.getByPlaceholder(/enter game id/i)).toHaveCount(0);
    await expect(page.getByText(/enter a game id to view analytics/i)).toHaveCount(0);
  });

  test('mobile menu includes Home, Venues, Help, and Record contest', async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await gotoApp(page, '/');
    await page.getByRole('button', { name: /open menu/i }).click();
    const menu = page.getByRole('dialog', { name: /^menu$/i });
    await expect(menu.getByRole('button', { name: /^home$/i })).toBeVisible();
    await expect(menu.getByRole('button', { name: /^venues$/i })).toBeVisible();
    await expect(menu.getByRole('button', { name: /^help$/i })).toBeVisible();
    await expect(menu.getByRole('button', { name: /^record contest$/i })).toBeVisible();
    await expect(menu.getByRole('button', { name: /^start contest$/i })).toHaveCount(0);
  });
});

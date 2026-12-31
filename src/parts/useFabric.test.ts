import { mockIPC } from "@tauri-apps/api/mocks";
import { act, renderHook } from "@testing-library/react";
import { expect, test } from "vitest";
import { useWithoutFabric } from "./useFabric";

test("an answer about the versions from before says nothing about those of now", async () => {
  const answers: Record<string, () => void> = {};
  mockIPC(async (_, args) => {
    const { game } = args as { game: string };
    await new Promise<void>((done) => (answers[game] = done));
    return { support: { type: "notSupported" }, problem: null };
  });
  const answer = (game: string) =>
    act(async () => {
      answers[game]!();
      await new Promise((done) => setTimeout(done));
    });
  const { result, rerender } = renderHook((games: string[]) => useWithoutFabric(games), { initialProps: ["1.0"] });
  rerender(["1.1"]);
  await answer("1.0");
  expect(result.current).toBeUndefined();
  await answer("1.1");
  expect(result.current).toEqual(["1.1"]);
  // Until there is an answer about the next ones, nothing is known.
  rerender(["1.2"]);
  expect(result.current).toBeUndefined();
});

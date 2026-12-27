import { act, renderHook } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { useOnce } from "./useOnce";

test("after a mistake of the launcher itself the question can be asked again", async () => {
  const mistake = new Error("the bridge is gone");
  const ask = vi.fn().mockRejectedValueOnce(mistake).mockResolvedValue({ status: "ok" });
  const onDone = vi.fn();
  const { result } = renderHook(() => useOnce(ask, onDone));

  await act(() => expect(result.current.run()).rejects.toBe(mistake));
  expect(result.current.isBusy).toBe(false);
  expect(onDone).not.toHaveBeenCalled();

  await act(() => result.current.run());
  expect(ask).toHaveBeenCalledTimes(2);
  expect(onDone).toHaveBeenCalledOnce();
});

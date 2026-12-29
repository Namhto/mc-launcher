import { mockIPC } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import type { CoreError, Icon } from "../core/bindings";
import { iconsInTests } from "./icons-in-tests";
import { ModName, ModPicture } from "./ModLooks";

const OLD = "data:image/png;base64,b2xk";
const NEW = "data:image/png;base64,bmV3";
const offline: CoreError = { code: "network", message: "No answer." };

async function fail(answer: unknown): Promise<never> {
  await Promise.resolve();
  throw answer;
}

let icons: ReturnType<typeof iconsInTests>;
/** The groups of projects whose icons were fetched, and what comes. */
let fetched: string[][];
let fetch: (projects: string[]) => Promise<(string | null)[]>;
let looks: number;

const launcherHas = (has: Record<string, Partial<Icon>>) => (icons = iconsInTests(has));

beforeEach(() => {
  launcherHas({});
  fetched = [];
  fetch = (projects) => Promise.resolve(projects.map(() => NEW));
  looks = 0;
  mockIPC((command, args) => {
    if (command === "icons") {
      looks++;
      return icons.answer(args);
    }
    expect(command).toBe("fetch_icons");
    const { projects } = args as { projects: string[] };
    fetched.push(projects);
    return fetch(projects);
  });
});

const Row = ({ project }: { project: string }) => (
  <div data-testid={project}>
    <ModPicture of={{ project }} />
    <ModName name={project} />
  </div>
);
const open = async (...projects: string[]) => {
  render(projects.map((project) => <Row key={project} project={project} />));
  await act(() => new Promise((done) => setTimeout(done)));
};
const shown = (project: string) => {
  const picture = screen.getByTestId(project).querySelector(".mod-picture > *")!;
  return picture.tagName === "IMG" ? picture.getAttribute("src") : "cube";
};

test("the icons of a list are asked for at once, and only what is missing or old is fetched", async () => {
  launcherHas({ Sodium: { picture: OLD }, Iris: { picture: OLD, isFresh: false }, Jade: { isFresh: false } });
  let come: (icons: (string | null)[]) => void;
  fetch = () => new Promise((done) => (come = done));

  await open("Sodium", "Iris", "Jade", "Plain");

  expect(looks).toBe(1);
  expect(["Sodium", "Iris", "Jade", "Plain"].map(shown)).toEqual([OLD, OLD, "cube", "cube"]);
  expect(fetched).toEqual([["Iris", "Jade"]]);
  const OTHER = "data:image/png;base64,b3RoZXI=";
  await act(() => Promise.resolve(come([NEW, OTHER])));
  expect(["Sodium", "Iris", "Jade", "Plain"].map(shown)).toEqual([OLD, NEW, OTHER, "cube"]);
});

test("a long list is fetched in groups, and the first does not wait for the others", async () => {
  const projects = Array.from({ length: 12 }, (_, at) => `Mod ${at}`);
  launcherHas(Object.fromEntries(projects.map((project) => [project, { isFresh: false }])));
  fetch = (projects) => (projects.length === 10 ? Promise.resolve(projects.map(() => NEW)) : new Promise(() => {}));

  await open(...projects);

  expect(fetched.map((group) => group.length)).toEqual([10, 2]);
  expect([shown("Mod 0"), shown("Mod 9"), shown("Mod 10")]).toEqual([NEW, NEW, "cube"]);
});

test("a list that is opened again has its icons at once, and asks again for those that did not come", async () => {
  launcherHas({ Sodium: { picture: OLD }, Jade: { isFresh: false } });
  fetch = () => fail(offline);
  await open("Sodium", "Jade");
  expect(shown("Jade")).toBe("cube");
  cleanup();

  fetch = () => Promise.resolve([NEW]);
  render([<Row key="1" project="Sodium" />, <Row key="2" project="Jade" />]);
  expect(shown("Sodium")).toBe(OLD);
  await waitFor(() => expect(shown("Jade")).toBe(NEW));
  expect(icons.asked.map(({ data }) => data)).toEqual(["Sodium", "Jade", "Jade"]);
});

test("an icon that is on its way is not fetched again when its list is opened again", async () => {
  launcherHas({ Jade: { isFresh: false } });
  let come = () => {};
  let fetches = 0;
  fetch = () => {
    fetches += 1;
    return new Promise((done) => (come = () => done([NEW])));
  };
  for (let time = 0; time < 3; time += 1) {
    await open("Jade");
    cleanup();
  }
  expect(fetches).toBe(1);

  come();
  render(<Row project="Jade" />);
  await waitFor(() => expect(shown("Jade")).toBe(NEW));
});

test("an old icon stays when no newer one comes", async () => {
  launcherHas({ Iris: { picture: OLD, isFresh: false } });
  fetch = () => fail(offline);
  await open("Iris");
  expect(shown("Iris")).toBe(OLD);
});

test("a file is asked about by its name, and its icon is that of its content", async () => {
  launcherHas({ "lamps.jar": { picture: OLD } });
  const File = ({ file }: { file: string }) => <ModPicture of={{ instance: "modded", file, sha512: "ab" }} />;
  const { container, rerender } = render(<File file="lamps.jar" />);
  await waitFor(() => expect(container.querySelector("img")).not.toBeNull());
  rerender(<File file="lamps.jar.disabled" />);
  expect(container.querySelector("img")!.getAttribute("src")).toBe(OLD);
  expect(icons.asked).toEqual([{ type: "file", data: { instance: "modded", file: "lamps.jar" } }]);
  expect(fetched).toEqual([]);
});

test("the icon is decoration, and one that cannot be drawn is a cube", async () => {
  launcherHas({ Sodium: { picture: OLD } });
  await open("Sodium");
  expect(screen.queryByRole("img")).toBeNull();
  const picture = screen.getByTestId("Sodium").querySelector("img")!;
  expect(picture.alt).toBe("");
  fireEvent.error(picture);
  expect(shown("Sodium")).toBe("cube");
});

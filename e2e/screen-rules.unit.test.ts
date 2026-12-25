import { expect, test } from "vitest";
import { TECHNICAL } from "./screen-rules";

test("a technical value is told from the words and versions of a screen", () => {
  const technical = [
    "Folder C:\\Games\\instances",
    "C:/Games",
    "\\\\server\\games",
    "instances\\fabric",
    "%LOCALAPPDATA%",
    "/home/player/.minecraft",
    "~/games",
    "../mods/a.jar",
    "./config/x",
    "069a79f4-44e9-4726-a5be-fca90e38aaf5",
    "069a79f444e94726a5befca90e38aaf5",
    "da39a3ee5e6b4b0d3255bfef95601890afd80709",
    '"/home/player"',
    "fabric-loader-0.16.14",
    "fabric-loader-0.16.14-1.21.11",
    "neoforge-21.1.5",
    "1.21.11-forge-61.0.2",
    "0.16.14+build.3",
  ];
  const plain = [
    "Fabric Loader 0.20.1 · 4 GB memory",
    "26.4.1-rc-4",
    "148 of 239 MB, 62%",
    "on/off, client / server",
    "Played 17 Dec 2026 · 96 h in total",
    "Vanilla+ essentials",
    "Open https://aka.ms/devicelogin",
    "https://modrinth.com/mod/sodium",
    "my-1.21.4-world",
    "Type /gamemode to change it",
    "1+1",
  ];

  expect(technical.filter((text) => !TECHNICAL.test(text))).toEqual([]);
  expect(plain.filter((text) => TECHNICAL.test(text))).toEqual([]);
});

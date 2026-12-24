# Data model: files on disk

Taken on 24 Dec 2026 from the original plan page, which no longer exists. The examples show the intended shape; the schema is fixed by the stories that implement each file.

Rules that hold for every file: JSON files sit beside the data they describe, carry a `schema` number, and are written atomically. Anything under `shared/` and `cache/` can be deleted and is downloaded again. Tokens never appear in any file.

## Data folder

```
<data folder>/
├─ launcher.json          settings
├─ accounts.json          IDs and names, no tokens
├─ servers.json           server book with scopes
├─ shared/                read-only, verified by hash
│  ├─ versions/26.4.1/    26.4.1.json, 26.4.1.jar
│  ├─ versions/fabric-loader-0.20.1-26.4.1/
│  ├─ libraries/          Maven layout
│  ├─ assets/             indexes/, objects/ by hash
│  └─ java/java-runtime-epsilon/windows-x64/
├─ cache/                 HTTP answers, icons, downloads
├─ presets/vanilla-essentials.json
└─ instances/
   └─ fabric-performance/
      ├─ instance.json
      ├─ content.lock.json
      ├─ history/         earlier mod sets
      ├─ datapacks/       data pack shelf
      ├─ backups/         world backups
      └─ .minecraft/      the game directory
         ├─ mods/  resourcepacks/  shaderpacks/
         ├─ saves/  config/  options.txt
         ├─ servers.dat   written before each start
         └─ logs/  crash-reports/  screenshots/
```

Deleting `shared/` or `cache/` loses nothing: both are downloaded again. Deleting an instance folder removes that instance and nothing else.

## instance.json

```
{
  "schema": 1,
  "id": "fabric-performance",
  "name": "Fabric Performance",
  "game": { "version": "26.4.1", "type": "release" },
  "loader": { "kind": "fabric", "version": "0.20.1" },
  "java": {
    "mode": "managed",
    "memoryMb": 6144,
    "gc": null,
    "extraArgs": ["-Dfile.encoding=UTF-8"]
  },
  "presets": ["vanilla-essentials"],
  "pack": null
}
```

In `java`, a missing or null value means "follow the preset, then the launcher default". `pack` names the modpack and version an instance was installed from.

## presets/vanilla-essentials.json

```
{
  "schema": 1,
  "name": "Vanilla+ essentials",
  "description": "Performance and small comforts",
  "loader": "fabric",
  "builds": "release",
  "java": { "memoryMb": 4096,
    "extraArgs": ["-XX:+AlwaysPreTouch"] },
  "entries": [
    { "source": "modrinth", "project": "P7dR8mSH",
      "slug": "fabric-api" },
    { "source": "modrinth", "project": "AANobbMI",
      "slug": "sodium" },
    { "source": "modrinth", "project": "YL57xq9U",
      "slug": "iris", "optional": true },
    { "source": "modrinth", "project": "OCf6QSF2",
      "slug": "show-player-health", "kind": "datapack" }
  ]
}
```

A preset names projects and holds no files or versions. An entry can be optional, or pinned to one version. An entry is a mod unless it says `"kind": "datapack"`. The `java` block is optional too.

## content.lock.json, one entry

```
{
  "kind": "mod",
  "source": "modrinth",
  "project": "AANobbMI",
  "version": "Q5eO2uNw",
  "name": "Sodium",
  "versionName": "mc26.4-0.9.4-fabric",
  "file": "mods/sodium-fabric-0.9.4+mc26.4.jar",
  "size": 2228088,
  "sha512": "…",
  "reason": { "type": "preset", "id": "vanilla-essentials" },
  "enabled": true
}
```

The reason is one of preset, pack, user, dependency (with the mod that needs it) or local file. It is what lets the launcher remove a library when nothing needs it any more, and never remove a mod the player added.

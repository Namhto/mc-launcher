import { crc32 } from "node:zlib";

/** An archive with these files, which are not packed. */
function archive(files: [name: string, content: Buffer][]) {
  let at = 0;
  const parts = files.map(([name, content]) => {
    /** What both places say about the file: the version, how it is packed, its checksum and its sizes. */
    const about = Buffer.alloc(26);
    about.writeUInt16LE(20, 0);
    about.writeUInt32LE(crc32(content), 10);
    about.writeUInt32LE(content.length, 14);
    about.writeUInt32LE(content.length, 18);
    about.writeUInt16LE(name.length, 22);
    const file = Buffer.concat([Buffer.from("PK\x03\x04"), about, Buffer.from(name), content]);
    /** Its place in the archive comes last. */
    const rest = Buffer.alloc(14);
    rest.writeUInt32LE(at, 10);
    at += file.length;
    return { file, entry: Buffer.concat([Buffer.from("PK\x01\x02\x14\x00"), about, rest, Buffer.from(name)]) };
  });
  const entries = Buffer.concat(parts.map(({ entry }) => entry));
  const end = Buffer.alloc(22);
  end.write("PK\x05\x06", "latin1");
  end.writeUInt16LE(files.length, 8);
  end.writeUInt16LE(files.length, 10);
  end.writeUInt32LE(entries.length, 12);
  end.writeUInt32LE(at, 16);
  return Buffer.concat([...parts.map(({ file }) => file), entries, end]);
}

interface Rest {
  id?: string;
  version?: string;
  description?: string;
  /** What it needs besides the loader. */
  depends?: Record<string, string>;
  /** A mod that is packed into it. */
  inside?: Buffer;
}

/** A mod for Fabric that runs with these versions of the loader. */
export function aMod(name: string, fabricloader: string, { id = "a-mod", version = "1", description = "", depends = {}, inside }: Rest = {}) {
  const jars = inside ? [{ file: "inside.jar" }] : [];
  const about = { schemaVersion: 1, id, version, name, description, depends: { fabricloader, ...depends }, jars };
  return archive([["fabric.mod.json", Buffer.from(JSON.stringify(about))], ...(inside ? [["inside.jar", inside] as [string, Buffer]] : [])]);
}

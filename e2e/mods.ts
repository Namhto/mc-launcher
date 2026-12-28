import { crc32 } from "node:zlib";

/** An archive with one file, which is not packed. */
function archive(name: string, text: string) {
  const content = Buffer.from(text);
  /** What both places say about the file: the version, how it is packed, its checksum and its sizes. */
  const about = Buffer.alloc(26);
  about.writeUInt16LE(20, 0);
  about.writeUInt32LE(crc32(content), 10);
  about.writeUInt32LE(content.length, 14);
  about.writeUInt32LE(content.length, 18);
  about.writeUInt16LE(name.length, 22);
  const file = Buffer.concat([Buffer.from("PK\x03\x04"), about, Buffer.from(name), content]);
  const entry = Buffer.concat([Buffer.from("PK\x01\x02\x14\x00"), about, Buffer.alloc(14), Buffer.from(name)]);
  const end = Buffer.alloc(22);
  end.write("PK\x05\x06", "latin1");
  end.writeUInt16LE(1, 8);
  end.writeUInt16LE(1, 10);
  end.writeUInt32LE(entry.length, 12);
  end.writeUInt32LE(file.length, 16);
  return Buffer.concat([file, entry, end]);
}

/** A mod for Fabric that runs with these versions of the loader, and needs what `depends` says besides. */
export const aMod = (name: string, fabricloader: string, { id = "a-mod", version = "1", description = "", depends = {} } = {}) =>
  archive("fabric.mod.json", JSON.stringify({ schemaVersion: 1, id, version, name, description, depends: { fabricloader, ...depends } }));

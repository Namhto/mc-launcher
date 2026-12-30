import { crc32, deflateSync } from "node:zlib";

/** A picture of one colour, as wide as it is high. */
export function aPng(side: number, [red, green, blue]: [number, number, number]) {
  const part = (kind: string, content: Buffer) => {
    const named = Buffer.concat([Buffer.from(kind), content]);
    const [length, sum] = [Buffer.alloc(4), Buffer.alloc(4)];
    length.writeUInt32BE(content.length);
    sum.writeUInt32BE(crc32(named));
    return Buffer.concat([length, named, sum]);
  };
  const size = Buffer.alloc(13);
  size.writeUInt32BE(side, 0);
  size.writeUInt32BE(side, 4);
  // Three colours of 8 bits.
  size.set([8, 2], 8);
  const line = Buffer.from([0, ...Array.from({ length: side }, () => [red, green, blue]).flat()]);
  const lines = Buffer.concat(Array.from({ length: side }, () => line));
  return Buffer.concat([Buffer.from("\x89PNG\r\n\x1a\n", "latin1"), part("IHDR", size), part("IDAT", deflateSync(lines)), part("IEND", Buffer.alloc(0))]);
}

/** A picture that says it is 1 pixel wide and high, and holds one that is 3000 pixels wide. */
export function aHugeGif() {
  // Each pixel is a byte of its own as long as the list of colours is begun anew (128) before it gets too long.
  const pixels = Array.from({ length: 30 }, () => [128, ...Array.from({ length: 100 }, () => 1)]).flat();
  const codes = Buffer.from([...pixels, 129]);
  const pieces = Array.from({ length: Math.ceil(codes.length / 255) }, (_, at) => codes.subarray(at * 255, (at + 1) * 255));
  return Buffer.concat([
    // The screen, and a table of 128 colours.
    Buffer.from("GIF89a\x01\0\x01\0\x86\0\0", "latin1"),
    Buffer.alloc(3 * 128, 200),
    // Where the picture lies: 3000 by 1.
    Buffer.from([0x2c, 0, 0, 0, 0, 0xb8, 0x0b, 1, 0, 0, 7]),
    ...pieces.flatMap((piece) => [Buffer.from([piece.length]), piece]),
    Buffer.from([0, 0x3b]),
  ]);
}

/** An archive with these files, which are not packed. */
export function archive(files: [name: string, content: Buffer][]) {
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
  icon?: Buffer;
}

/** A mod for Fabric that runs with these versions of the loader. */
export function aMod(name: string, fabricloader: string, { id = "a-mod", version = "1", description = "", depends = {}, inside, icon }: Rest = {}) {
  const jars = inside ? [{ file: "inside.jar" }] : [];
  const about = { schemaVersion: 1, id, version, name, description, depends: { fabricloader, ...depends }, jars, icon: icon && "icon.png" };
  const more: [string, Buffer | undefined][] = [["inside.jar", inside], ["icon.png", icon]];
  return archive([["fabric.mod.json", Buffer.from(JSON.stringify(about))], ...more.filter((one): one is [string, Buffer] => one[1] !== undefined)]);
}

import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";
import { gzipSync } from "node:zlib";

/** A value with its tag in the format NBT, which goes behind its name. */
interface Value {
  tag: number;
  content: Buffer;
}

const nameOf = (value: string) => {
  const length = Buffer.alloc(2);
  length.writeUInt16BE(Buffer.byteLength(value));
  return Buffer.concat([length, Buffer.from(value)]);
};

export const text = (value: string): Value => ({ tag: 8, content: nameOf(value) });
export const byte = (value: number): Value => ({ tag: 1, content: Buffer.from([value]) });

export function int(value: number): Value {
  const content = Buffer.alloc(4);
  content.writeInt32BE(value);
  return { tag: 3, content };
}

/** A moment as Java writes it. */
export function moment(at: Date): Value {
  const content = Buffer.alloc(8);
  content.writeBigInt64BE(BigInt(at.getTime()));
  return { tag: 4, content };
}

export const compound = (values: Record<string, Value>): Value => ({
  tag: 10,
  content: Buffer.concat([...Object.entries(values).flatMap(([name, { tag, content }]) => [Buffer.from([tag]), nameOf(name), content]), Buffer.from([0])]),
});

/** A `level.dat` as the game writes it, with these values and no others. */
export function levelDat(data: Record<string, Value>): Buffer {
  const all = compound({ Data: compound(data) });
  return gzipSync(Buffer.concat([Buffer.from([all.tag]), nameOf(""), all.content]));
}

/** Puts the files of a world into an instance, and gives its folder. */
export async function putWorld(dataFolder: string, instance: string, world: string, files: Record<string, Buffer | string>): Promise<string> {
  const folder = path.join(dataFolder, "instances", instance, ".minecraft", "saves", world);
  for (const [name, content] of Object.entries(files)) {
    const file = path.join(folder, name);
    await mkdir(path.dirname(file), { recursive: true });
    await writeFile(file, content);
  }
  return folder;
}

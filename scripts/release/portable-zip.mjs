// Portable Windows ZIP (ticket W3-01): `skillport.exe` at the archive root,
// the layout 1.x produced with `Compress-Archive -Path skillport.exe`.
//
// A small deflate ZIP writer instead of a shell tool, so the archive is the
// same on every host and byte-for-byte reproducible for the same input.
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";

const VERSION_NEEDED = 20; // 2.0: deflate
const FLAG_UTF8 = 0x0800;
const METHOD_DEFLATE = 8;

/** MS-DOS date and time of `date` in local time, 2-second resolution. */
function dosDateTime(date) {
  const year = Math.min(Math.max(date.getFullYear(), 1980), 2107);
  const time = (date.getHours() << 11) | (date.getMinutes() << 5) | Math.floor(date.getSeconds() / 2);
  const day = ((year - 1980) << 9) | ((date.getMonth() + 1) << 5) | date.getDate();
  return { time, day };
}

/**
 * Build a ZIP archive. `entries`: `{ name, data: Buffer, modified: Date }`,
 * names relative with `/` separators. Archives over 4 GiB are not needed.
 */
export function createZip(entries) {
  const locals = [];
  const centrals = [];
  let offset = 0;
  for (const { name, data, modified } of entries) {
    const nameBytes = Buffer.from(name, "utf8");
    const compressed = zlib.deflateRawSync(data, { level: 9 });
    const crc = zlib.crc32(data);
    const { time, day } = dosDateTime(modified);

    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(VERSION_NEEDED, 4);
    local.writeUInt16LE(FLAG_UTF8, 6);
    local.writeUInt16LE(METHOD_DEFLATE, 8);
    local.writeUInt16LE(time, 10);
    local.writeUInt16LE(day, 12);
    local.writeUInt32LE(crc, 14);
    local.writeUInt32LE(compressed.length, 18);
    local.writeUInt32LE(data.length, 22);
    local.writeUInt16LE(nameBytes.length, 26);
    local.writeUInt16LE(0, 28);
    locals.push(local, nameBytes, compressed);

    const central = Buffer.alloc(46);
    central.writeUInt32LE(0x02014b50, 0);
    central.writeUInt16LE(VERSION_NEEDED, 4);
    central.writeUInt16LE(VERSION_NEEDED, 6);
    central.writeUInt16LE(FLAG_UTF8, 8);
    central.writeUInt16LE(METHOD_DEFLATE, 10);
    central.writeUInt16LE(time, 12);
    central.writeUInt16LE(day, 14);
    central.writeUInt32LE(crc, 16);
    central.writeUInt32LE(compressed.length, 20);
    central.writeUInt32LE(data.length, 24);
    central.writeUInt16LE(nameBytes.length, 28);
    central.writeUInt32LE(0x20, 38); // FILE_ATTRIBUTE_ARCHIVE
    central.writeUInt32LE(offset, 42);
    centrals.push(central, nameBytes);

    offset += local.length + nameBytes.length + compressed.length;
  }
  const centralDirectory = Buffer.concat(centrals);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(entries.length, 8);
  end.writeUInt16LE(entries.length, 10);
  end.writeUInt32LE(centralDirectory.length, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...locals, centralDirectory, end]);
}

/** Write the portable ZIP holding `binary` as `<mainBinaryName>.exe` and optional notice file. */
export function writePortableZip({ binary, mainBinaryName, noticesPath, outputPath }) {
  const entries = [{ name: `${mainBinaryName}.exe`, data: fs.readFileSync(binary), modified: fs.statSync(binary).mtime }];
  if (noticesPath) {
    entries.push({
      name: path.basename(noticesPath),
      data: fs.readFileSync(noticesPath),
      modified: fs.statSync(noticesPath).mtime,
    });
  }
  const zip = createZip(entries);
  fs.mkdirSync(path.dirname(outputPath), { recursive: true });
  fs.writeFileSync(outputPath, zip);
  return outputPath;
}

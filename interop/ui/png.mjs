// Reads the pictures that browsers make: 8 bits a colour, not interlaced. Gives `at(x, y)`, which is [red, green, blue].
import { inflateSync } from 'node:zlib';

export function read(png) {
  const width = png.readUInt32BE(16), [depth, kind, , , interlaced] = png.subarray(24, 29), size = { 2: 3, 6: 4 }[kind];
  if (depth !== 8 || !size || interlaced) throw new Error(`a picture of another kind: ${depth} bits, ${kind}`);
  const parts = [];
  for (let i = 8; i < png.length; i += 12 + png.readUInt32BE(i))
    if (png.toString('latin1', i + 4, i + 8) === 'IDAT') parts.push(png.subarray(i + 8, i + 8 + png.readUInt32BE(i)));
  const data = inflateSync(Buffer.concat(parts)), line = width * size;
  for (let row = 0; row * (line + 1) < data.length; row++) {
    const start = row * (line + 1) + 1, filter = data[start - 1];
    for (let i = 0; i < line; i++) {
      const left = i < size ? 0 : data[start + i - size], up = row ? data[start + i - line - 1] : 0, corner = row && i >= size ? data[start + i - line - 1 - size] : 0;
      const guess = left + up - corner, [a, b, c] = [left, up, corner].map(x => Math.abs(guess - x));
      data[start + i] += [0, left, up, (left + up) >> 1, a <= b && a <= c ? left : b <= c ? up : corner][filter];
    }
  }
  return { at: (x, y) => [...data.subarray(Math.round(y) * (line + 1) + 1 + Math.round(x) * size).subarray(0, 3)] };
}

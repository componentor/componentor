// Pictures for the tests: each one different, because the site keeps the same file only once.
import { randomBytes } from 'node:crypto';
import { crc32, deflateSync } from 'node:zlib';

const chunk = (name, data) => {
  const body = Buffer.concat([Buffer.from(name), data]);
  const [size, check] = [Buffer.alloc(4), Buffer.alloc(4)];
  size.writeUInt32BE(data.length);
  check.writeUInt32BE(crc32(body));
  return Buffer.concat([size, body, check]);
};

/** A photo as a file that a browser can choose. With `noise` it's as large as photos are. With `clear`
 * its left half is seen through. `note` is how many bytes of notes are in it that no program shows. */
export function photo(name, { width = 600, height = 400, noise = false, clear = false, note = 0 } = {}) {
  const [red, green, blue] = randomBytes(3);
  const random = noise && randomBytes(width * height);
  const each = clear ? 4 : 3;
  const rows = Buffer.alloc(height * (width * each + 1));
  for (let y = 0; y < height; y += 1) {
    for (let x = 0; x < width; x += 1) {
      const [at, shade] = [y * (width * each + 1) + 1 + x * each, random ? random[y * width + x] : (x * 60) / width + (y * 60) / height];
      [rows[at], rows[at + 1], rows[at + 2]] = [red + shade, green + shade, blue + shade].map((value) => value % 256);
      if (clear) rows[at + 3] = x < width / 2 ? 0 : 255;
    }
  }
  const head = Buffer.alloc(13);
  head.writeUInt32BE(width, 0);
  head.writeUInt32BE(height, 4);
  head.set([8, clear ? 6 : 2, 0, 0, 0], 8);
  const parts = [chunk('IHDR', head), ...(note ? [chunk('tEXt', Buffer.alloc(note, 'a'))] : []), chunk('IDAT', deflateSync(rows, { level: 1 })), chunk('IEND', Buffer.alloc(0))];
  return { name, mimeType: 'image/png', buffer: Buffer.concat([Buffer.from('89504e470d0a1a0a', 'hex'), ...parts]) };
}

/** A photo that a phone was held on its side for, and its colors: red to the left and blue to the right, once it's turned.
 * The browser makes it, and the note about the camera is put in after that. */
export async function turned(page, name, [width, height]) {
  const made = await page.evaluate(async ([width, height, shade]) => {
    // A quarter turn is left: what is up here ends up to the right.
    const canvas = Object.assign(document.createElement('canvas'), { width: height, height: width });
    const context = canvas.getContext('2d');
    context.fillStyle = `rgb(${shade} 0 230)`;
    context.fillRect(0, 0, height, width / 2);
    context.fillStyle = `rgb(230 0 ${shade})`;
    context.fillRect(0, width / 2, height, width / 2);
    const blob = await new Promise((done) => canvas.toBlob(done, 'image/jpeg', 0.9));
    const reader = new FileReader();
    return new Promise((done) => {
      reader.onload = () => done(reader.result.split(',')[1]);
      reader.readAsDataURL(blob);
    });
  }, [width, height, randomBytes(1)[0] % 40]);
  const plain = Buffer.from(made, 'base64');
  const note = Buffer.from('ffe10022457869660000' + '4d4d002a00000008' + '0001' + '011200030000000100060000' + '00000000', 'hex');
  return { name, mimeType: 'image/jpeg', buffer: Buffer.concat([plain.subarray(0, 2), note, plain.subarray(2)]) };
}

/** A film of two pictures, in two colors. */
export function film(name) {
  const colors = randomBytes(6);
  const frame = (code) => Buffer.from([0x21, 0xf9, 4, 0, 50, 0, 0, 0, 0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, code, 1, 0]);
  const loops = Buffer.concat([Buffer.from([0x21, 0xff, 11]), Buffer.from('NETSCAPE2.0'), Buffer.from([3, 1, 0, 0, 0])]);
  const buffer = Buffer.concat([Buffer.from('GIF89a'), Buffer.from([1, 0, 1, 0, 0x80, 0, 0]), colors, loops, frame(0x44), frame(0x4c), Buffer.from([0x3b])]);
  return { name, mimeType: 'image/gif', buffer };
}

export const drawing = (name, inside = '') => ({
  name, mimeType: 'image/svg+xml',
  buffer: Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 30">\n${inside}\n<circle cx="20" cy="15" r="${1 + randomBytes(4).readUInt32BE() / 2 ** 32}"/></svg>`),
});

/** 60 by 40 pixels with a color in each corner: red and green, blue and white. */
const CORNERS = {
  webp: Buffer.from('UklGRjYAAABXRUJQVlA4TCkAAAAvO8AJAAWRts38q7jOOxgfEAgkoU4/h0AgCXX6Ofo/AUxeyc2B5SM3BwA=', 'base64'),
  png: Buffer.from('iVBORw0KGgoAAAANSUhEUgAAADwAAAAoCAIAAAAt2Q6oAAAAQElEQVR42u3OMREAIADEsPevAnWIYEJFt/QqILtb9E42NDQ0NDQ0NDQ0NDQ0dHLHflnQ0NDQ0NDQ0NDQ0NDQSR+TnoulgzZn9gAAAABJRU5ErkJggg==', 'base64'),
};

/** The same with what a camera writes about how it was held, from 1 to 8. */
export function corners(format, turn) {
  const note = Buffer.from(`4d4d002a0000000800010112000300000001000${turn}000000000000`, 'hex');
  const plain = CORNERS[format];
  if (format === 'png') return Buffer.concat([plain.subarray(0, 33), chunk('eXIf', note), plain.subarray(33)]);
  const piece = (kind, data) => {
    const size = Buffer.alloc(4);
    size.writeUInt32LE(data.length);
    return Buffer.concat([Buffer.from(kind), size, data]);
  };
  const about = Buffer.from([8, 0, 0, 0, 59, 0, 0, 39, 0, 0]);
  return piece('RIFF', Buffer.concat([Buffer.from('WEBP'), piece('VP8X', about), plain.subarray(12), piece('EXIF', note)]));
}

/** A picture of 16 by 16 pixels, and a film of two of them. */
export const AVIF = {
  still: Buffer.from('AAAAIGZ0eXBhdmlmAAAAAGF2aWZtaWYxbWlhZk1BMUEAAADrbWV0YQAAAAAAAAAhaGRscgAAAAAAAAAAcGljdAAAAAAAAAAAAAAAAAAAAAAOcGl0bQAAAAAAAQAAAB5pbG9jAAAAAEQAAAEAAQAAAAEAAAETAAAAJgAAAChpaW5mAAAAAAABAAAAGmluZmUCAAAAAAEAAGF2MDFDb2xvcgAAAABqaXBycAAAAEtpcGNvAAAAFGlzcGUAAAAAAAAAEAAAABAAAAAQcGl4aQAAAAADCAgIAAAADGF2MUOBIAAAAAAAE2NvbHJuY2x4AAEADQAGgAAAABdpcG1hAAAAAAAAAAEAAQQBAoMEAAAALm1kYXQSAAoIOAz/2kBDQaQyGBrCYuTmGGGBQAAAdX1ZvcyhVxA/i9i8WQ==', 'base64'),
  film: Buffer.from('AAAALGZ0eXBhdmlzAAAAAGF2aWZhdmlzbXNmMWlzbzhtaWYxbWlhZk1BMUEAAADrbWV0YQAAAAAAAAAhaGRscgAAAAAAAAAAcGljdAAAAAAAAAAAAAAAAAAAAAAOcGl0bQAAAAAAAQAAAB5pbG9jAAAAAEQAAAEAAQAAAAEAAAPlAAAAJgAAAChpaW5mAAAAAAABAAAAGmluZmUCAAAAAAEAAGF2MDFDb2xvcgAAAABqaXBycAAAAEtpcGNvAAAAFGlzcGUAAAAAAAAAEAAAABAAAAAQcGl4aQAAAAADCAgIAAAADGF2MUOBIAAAAAAAE2NvbHJuY2x4AAEADQAGgAAAABdpcG1hAAAAAAAAAAEAAQQBAoMEAAACxm1vb3YAAAB4bXZoZAEAAAAAAAAA51NRMQAAAADnU1ExAAAAAv//////////AAEAAAEAAAAAAAAAAAAAAAABAAAAAAAAAAAAAAAAAAAAAQAAAAAAAAAAAAAAAAAAQAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAEAAAJGdHJhawAAAGh0a2hkAQAAAQAAAADnU1ExAAAAAOdTUTEAAAABAAAAAP//////////AAAAAAAAAAAAAAAAAAAAAAABAAAAAAAAAAAAAAAAAAAAAQAAAAAAAAAAAAAAAAAAQAAAAAAQAAAAEAAAAAAALGVkdHMAAAAkZWxzdAEAAAEAAAABAAAAAAAAAAIAAAAAAAAAAAABAAAAAAGqbWRpYQAAACxtZGhkAQAAAAAAAADnU1ExAAAAAOdTUTEAAAACAAAAAAAAAAJVxAAAAAAAIWhkbHIAAAAAAAAAAHBpY3QAAAAAAAAAAAAAAAAAAAABVW1pbmYAAAAUdm1oZAAAAAEAAAAAAAAAAAAAACRkaW5mAAAAHGRyZWYAAAAAAAAAAQAAAAx1cmwgAAAAAQAAARVzdGJsAAAAlXN0c2QAAAAAAAAAAQAAAIVhdjAxAAAAAAAAAAEAAAAAAAAAAAAAAAAAAAAAABAAEABIAAAASAAAAAAAAAABCkFPTSBDb2RpbmcAAAAAAAAAAAAAAAAAAAAAAAAAAAAAGP//AAAADGF2MUOBIAAAAAAAE2NvbHJuY2x4AAEADQAGgAAAABBjY3N0AAAAAHwAAAAAAAAYc3R0cwAAAAAAAAABAAAAAgAAAAEAAAAcc3RzYwAAAAAAAAABAAAAAQAAAAIAAAABAAAAHHN0c3oAAAAAAAAAAAAAAAIAAAAmAAAAHwAAABRzdGNvAAAAAAAAAAEAAAPlAAAAFHN0c3MAAAAAAAAAAQAAAAEAAABNbWRhdBIACgwgAAABn/m18kBDQaQyFBAAzAAAAoAAAACpjmiA3WUgXTOgEgAyGzADwIAAAAbMAAACgAAgABhTx0kbyhj0QuJ5QA==', 'base64'),
};

/** Upload without the screen, for tests about something else. */
export const put = (page, { name, buffer }) => page.evaluate(async ([name, bytes]) => {
  const body = Uint8Array.from(atob(bytes), (letter) => letter.charCodeAt(0));
  const answer = await fetch(`/api/v1/media?name=${encodeURIComponent(name)}`, { method: 'POST', headers: { 'content-type': 'application/octet-stream' }, body });
  return (await answer.json()).picture;
}, [name, buffer.toString('base64')]);

/** Four seconds of video, blue and then red, 128 by 72 pixels: smaller ones don't play everywhere. It's VP9, which the browsers of the
 * tests can play, and says that it was filmed in Oslo. */
export const clip = (name) => ({
  name, mimeType: 'video/mp4',
  buffer: Buffer.from('AAAAHGZ0eXBpc29tAAACAGlzb21pc28ybXA0MQAAA5Jtb292AAAAbG12aGQAAAAAAAAAAAAAAAAAAAPoAAAPoAABAAABAAAAAAAAAAAAAAAAAQAAAAAAAAAAAAAAAAAAAAEAAAAAAAAAAAAAAAAAAEAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAACAAACmXRyYWsAAABcdGtoZAAAAAMAAAAAAAAAAAAAAAEAAAAAAAAPoAAAAAAAAAAAAAAAAAAAAAAAAQAAAAAAAAAAAAAAAAAAAAEAAAAAAAAAAAAAAAAAAEAAAAAAgAAAAEgAAAAAACRlZHRzAAAAHGVsc3QAAAAAAAAAAQAAD6AAAAAAAAEAAAAAAhFtZGlhAAAAIG1kaGQAAAAAAAAAAAAAAAAAACgAAACgAFXEAAAAAAAtaGRscgAAAAAAAAAAdmlkZQAAAAAAAAAAAAAAAFZpZGVvSGFuZGxlcgAAAAG8bWluZgAAABR2bWhkAAAAAQAAAAAAAAAAAAAAJGRpbmYAAAAcZHJlZgAAAAAAAAABAAAADHVybCAAAAABAAABfHN0YmwAAACoc3RzZAAAAAAAAAABAAAAmHZwMDkAAAAAAAAAAQAAAAAAAAAAAAAAAAAAAAAAgABIAEgAAABIAAAAAAAAAAEYTGF2YzYyLjI4LjEwMSBsaWJ2cHgtdnA5AAAAAAAAAAAY//8AAAAUdnBjQwEAAAAACoICAgIAAAAAAApmaWVsAQAAAAAQcGFzcAAAAAEAAAABAAAAFGJ0cnQAAAAAAAADSAAAAAAAAAAYc3R0cwAAAAAAAAABAAAAFAAACAAAAAAgc3RzcwAAAAAAAAAEAAAAAQAAAAYAAAALAAAAEAAAABxzdHNjAAAAAAAAAAEAAAABAAAAFAAAAAEAAABkc3RzegAAAAAAAAAAAAAAFAAAACkAAAAQAAAAEAAAABAAAAAQAAAAKQAAABAAAAAQAAAAEAAAABAAAAApAAAAEAAAABAAAAAQAAAAEAAAACkAAAAQAAAAEAAAABAAAAAQAAAAFHN0Y28AAAAAAAAAAQAAA74AAACFdWR0YQAAAFptZXRhAAAAAAAAACFoZGxyAAAAAAAAAABtZGlyYXBwbAAAAAAAAAAAAAAAAC1pbHN0AAAAJal0b28AAAAdZGF0YQAAAAEAAAAATGF2ZjYyLjEyLjEwMQAAACNsb2NpAAAAAAAAAAAACsCQADvp9QAAAABlYXJ0aAAAAAAACGZyZWUAAAGsbWRhdIJJg0IAB/AEdgA4JBwZTgAAMGAAAHi5/4SX///yKP/iVe3NAfhkD9AAhgBAkhwAXgAAAyAAAFj/WoYAQJIcAF0AAAMgAABY/1qGAECSHABeAAADIAAAWP9ahgBAkhwAW8AAAyAAAFj/WoJJg0IAB/AEdgA4JBwZTgAAMGAAAHi5/4SX///yKP/iVe3NAfhkD9AAhgBAkhwAXQAAAyAAAFj/WoYAQJIcAF4AAAMgAABY/1qGAECSHABZgAADIAAAWP9ahgBAkhwAXgAAAyAAAFj/WoJJg0IAB/AEdgA4JBwZTgAAMGAAABO/+mAAAR///Qpf////iSSDXJAAhgBAkhwAXgAAAyAAAFj/WoYAQJIcAFvAAAMgAABY/1qGAECSHABeAAADIAAAWP9ahgBAkhwAXQAAAyAAAFj/WoJJg0IAB/AEdgA4JBwZTgAAMGAAABO/+mAAAR///Qpf////iSSDXJAAhgBAkhwAWYAAAyAAAFj/WoYAQJIcAF4AAAMgAABY/1qGAECSHABdAAADIAAAWP9ahgBAkhwAXgAAAyAAAFj/Wg==', 'base64'),
});

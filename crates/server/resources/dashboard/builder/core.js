// The core of the program, in the browser: the same code that the server has, so what is seen while somebody builds is what
// visitors get. It takes a question and gives an answer, both as JSON. The questions are in `builder.rs` of
// `platform-browser`.

/** Gives the function that asks it. An answer has `error` when something can't be done. */
export async function core(address) {
  let memory;
  // Any call can make the memory larger, and then its buffer is another one.
  const random = (at, length) => { crypto.getRandomValues(new Uint8Array(memory.buffer, at, length)); };
  const { instance } = await WebAssembly.instantiateStreaming(fetch(address), { browser: { random } });
  const { room, act, answer, length } = instance.exports;
  ({ memory } = instance.exports);
  const [to, from] = [new TextEncoder(), new TextDecoder()];
  return (question) => {
    const bytes = to.encode(JSON.stringify(question));
    const at = room(bytes.length);
    new Uint8Array(memory.buffer, at, bytes.length).set(bytes);
    act();
    const [begin, many] = [answer(), length()];
    return JSON.parse(from.decode(new Uint8Array(memory.buffer, begin, many)));
  };
}

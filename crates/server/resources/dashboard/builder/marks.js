// What is bold, italic or a link in a text, when the text changes in the panel, where only the words are.

/** What a new text does to the marks in it: they stay on the words that they were on. */
export function moveMarks(marks, was, is) {
  // Marks count whole characters, also those that JavaScript counts as two.
  const [before, after] = [[...was], [...is]];
  let start = 0;
  while (start < Math.min(before.length, after.length) && before[start] === after[start]) start += 1;
  let end = 0;
  while (end < Math.min(before.length, after.length) - start && before.at(-1 - end) === after.at(-1 - end)) end += 1;
  const [last, by] = [before.length - end, after.length - before.length];
  // Words that are only put in, right before a mark, aren't a part of it.
  const isStart = (at, isEnd) => at === start && !isEnd && last > start;
  const move = (at, isEnd) => (at < start || isStart(at, isEnd) ? at : at >= last ? at + by : isEnd ? start : after.length - end);
  return marks.map((mark) => ({ ...mark, from: move(mark.from, false), to: move(mark.to, true) })).filter(({ from, to }) => to > from);
}

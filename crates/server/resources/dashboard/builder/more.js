// Which of the choices for a look are there at once, which are behind "More", and which only say something together with others.

/** Those that few people need: the exact values of what a simpler choice says too. */
const MORE = ['radiusTopStart', 'radiusTopEnd', 'radiusBottomStart', 'radiusBottomEnd', 'backX', 'backY', 'backOpacity', 'backStart', 'backEnd', 'dotSize', 'dotGap', 'dotColor', 'titleFont', 'titleRoom', 'insideRoom'];
export const isMore = (name) => MORE.includes(name);

const isThere = (value) => value !== undefined && value !== 'none';

/** Whether a choice changes anything now. `valueOf` gives what counts for another one. */
export function saysSomething(name, valueOf, width) {
  const isTile = () => valueOf('backFit') === 'tile';
  switch (name) {
    case 'backFit':
    case 'backPosition':
    case 'backX':
    case 'backY':
    case 'backOpacity': return isThere(valueOf('backPicture'));
    case 'backWidth':
    case 'backRepeat': return isThere(valueOf('backPicture')) && isTile();
    case 'backPlays': return /^https?:/.test(valueOf('backVideo') ?? '');
    case 'backPause':
    case 'backStart':
    case 'backEnd': return isThere(valueOf('backVideo'));
    case 'frameColor':
    case 'frameGap': return isThere(valueOf('frameWidth'));
    case 'bulletColor': return isThere(valueOf('bullet'));
    // A list has the same icon everywhere.
    case 'bullet': return width === 'base';
    default: return true;
  }
}

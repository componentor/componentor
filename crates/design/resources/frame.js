// What the frame needs beyond HTML and CSS. Dialogs, menus and the phone's menu open without this file, because the
// browser does it. This adds the arrow keys, and what older browsers lack.
//
// A page can be used before this has started, on a slow connection for a long time. So it first looks at what was
// done already, and goes on from there.

/** What can be pressed in a menu: right in it, or in a part of it that is brought up to date by itself. */
const ITEMS = ':scope > :is(a, button), :scope > .as-is > :is(a, button)';

/** Arrow keys, Home, End and the first letter, in a menu that a button opens. */
class Menu extends HTMLElement {
  connectedCallback() {
    this.button = this.querySelector('[popovertarget]');
    this.list = this.querySelector('[popover]');
    this.button.setAttribute('aria-haspopup', 'menu');
    this.list.setAttribute('role', 'menu');
    this.name();
    // What is in it can have changed since.
    this.list.addEventListener('beforetoggle', () => this.name());
    document.addEventListener('refreshed', () => this.name());
    this.list.addEventListener('toggle', ({ newState }) => {
      if (newState === 'open') this.opened();
    });
    this.list.addEventListener('click', ({ target }) => {
      if (target.closest('[role="menuitem"]')) this.list.hidePopover();
    });
    this.list.addEventListener('keydown', (event) => this.pressed(event));
    // Someone opened it before this was here.
    if (this.list.matches(':popover-open')) this.opened();
  }

  name() {
    for (const item of this.list.querySelectorAll(ITEMS)) {
      item.setAttribute('role', 'menuitem');
      item.tabIndex = -1;
    }
  }

  items() {
    return [...this.list.querySelectorAll(`${ITEMS}, :scope > fieldset > button`)].filter((item) => !item.disabled && item.checkVisibility());
  }

  opened() {
    // Browsers without anchor positioning get the place from here. On a phone it's at the bottom.
    if (!CSS.supports('position-area', 'bottom') && !matchMedia('(max-width: 40rem)').matches) {
      const button = this.button.getBoundingClientRect();
      const { offsetWidth: width, offsetHeight: height } = this.list;
      const below = button.bottom + height + 8 < innerHeight;
      this.list.style.top = `${below ? button.bottom : Math.max(8, button.top - height - 8)}px`;
      this.list.style.left = `${Math.max(8, Math.min(button.right - width, innerWidth - width - 8))}px`;
    }
    if (!this.list.contains(document.activeElement)) this.items()[0]?.focus();
  }

  pressed(event) {
    const items = this.items();
    const now = items.indexOf(document.activeElement);
    const to = {
      ArrowDown: (now + 1) % items.length,
      ArrowUp: (now - 1 + items.length) % items.length,
      Home: 0,
      End: items.length - 1,
    }[event.key];
    if (to !== undefined) {
      event.preventDefault();
      items[to].focus();
    } else if (event.key === 'Tab') {
      this.list.hidePopover();
    } else if (event.key.length === 1 && event.key !== ' ' && !event.ctrlKey && !event.metaKey && !event.altKey) {
      const next = [...items.slice(now + 1), ...items.slice(0, now + 1)];
      next.find((item) => item.textContent.trim().toLowerCase().startsWith(event.key.toLowerCase()))?.focus();
    }
  }
}

customElements.define('c-menu', Menu);

// `command` and `closedby` open and close dialogs. Older browsers get the same from here.
if (!('command' in HTMLButtonElement.prototype)) {
  document.addEventListener('click', ({ target }) => {
    const button = target.closest?.('button[commandfor]');
    const dialog = button && document.getElementById(button.getAttribute('commandfor'));
    if (button?.getAttribute('command') === 'show-modal') dialog.showModal();
    if (button?.getAttribute('command') === 'close') dialog.close();
  });
}
if (!('closedBy' in HTMLDialogElement.prototype)) {
  document.addEventListener('click', ({ target }) => {
    if (target.matches?.('dialog[closedby="any"]')) target.close();
  });
}

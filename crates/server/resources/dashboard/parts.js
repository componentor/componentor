// What the parts need beyond HTML and CSS. Dialogs, menus and the phone's menu open without this
// file, because the browser does it. Each element here only adds to what is already on the page.
//
// A page can be used before this has started, on a slow connection for a long time. So each part first looks at what was
// done already, and goes on from there.

import { showTimes } from './times.js';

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
    for (const item of this.list.querySelectorAll(':scope > a, :scope > button')) {
      item.setAttribute('role', 'menuitem');
      item.tabIndex = -1;
    }
  }

  items() {
    return [...this.list.querySelectorAll(':scope > a, :scope > button:not(:disabled)')].filter((item) => item.checkVisibility());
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

/** Links to the sections below them become tabs that show one section at a time. */
class Tabs extends HTMLElement {
  connectedCallback() {
    this.bar = this.querySelector('.tabs');
    this.bar.setAttribute('role', 'tablist');
    this.tabs = [...this.bar.querySelectorAll('a')];
    this.panels = this.tabs.map((tab) => this.querySelector(tab.hash));
    this.tabs.forEach((tab, index) => {
      tab.id ||= `${this.panels[index].id}-tab`;
      tab.setAttribute('role', 'tab');
      tab.setAttribute('aria-controls', this.panels[index].id);
      this.panels[index].setAttribute('role', 'tabpanel');
      this.panels[index].setAttribute('aria-labelledby', tab.id);
      this.panels[index].tabIndex = 0;
      tab.addEventListener('click', (event) => {
        event.preventDefault();
        this.show(index);
      });
    });
    this.bar.addEventListener('keydown', (event) => {
      const now = this.tabs.indexOf(document.activeElement);
      const count = this.tabs.length;
      const to = {
        ArrowRight: (now + 1) % count,
        ArrowLeft: (now - 1 + count) % count,
        Home: 0,
        End: count - 1,
      }[event.key];
      if (to === undefined) return;
      event.preventDefault();
      this.tabs[to].focus();
      this.show(to);
    });
    const linked = this.tabs.findIndex((tab) => tab.hash === location.hash);
    this.show(Math.max(linked, 0));
  }

  show(index) {
    const before = this.tabs.find((tab) => tab.ariaSelected === 'true');
    this.tabs.forEach((tab, other) => {
      tab.setAttribute('aria-selected', String(other === index));
      tab.tabIndex = other === index ? 0 : -1;
      this.panels[other].hidden = other !== index;
    });
    const tab = this.tabs[index];
    if (!before || before === tab || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    // The line under the tab glides over from the one before.
    tab.animate(
      [{ transform: `translateX(${before.offsetLeft - tab.offsetLeft}px) scaleX(${before.offsetWidth / tab.offsetWidth})` }, { transform: 'none' }],
      { duration: 240, easing: 'cubic-bezier(.16, 1, .3, 1)', pseudoElement: '::after' },
    );
  }
}

/** Rows to choose from: all at once, a range with Shift, and how many. */
class List extends HTMLElement {
  // The rows come and go while the list is open, so they are looked up each time.
  get all() {
    return this.querySelector('[data-all]');
  }

  get rows() {
    return [...this.querySelectorAll('[data-row]')];
  }

  connectedCallback() {
    this.addEventListener('change', ({ target }) => {
      if (!target.matches('[data-all]')) return;
      for (const row of this.rows) row.checked = target.checked;
      this.count();
    });
    this.addEventListener('click', ({ target, shiftKey }) => {
      if (!target.matches('[data-row]')) return;
      const { rows } = this;
      const [from, to] = [rows.indexOf(this.last), rows.indexOf(target)].sort((a, b) => a - b);
      if (shiftKey && from >= 0) for (const between of rows.slice(from, to + 1)) between.checked = target.checked;
      this.last = target;
      this.count();
    });
    // The form is empty again only after its event.
    this.addEventListener('reset', () => setTimeout(() => this.count()));
    new MutationObserver(() => this.count()).observe(this, { childList: true, subtree: true });
    // What someone chose before this was here counts: all of them, or the one that a range starts at.
    const { rows } = this;
    const chosen = rows.filter((row) => row.checked);
    if (this.all?.checked && !chosen.length) for (const row of rows) row.checked = true;
    if (chosen.length === 1) [this.last] = chosen;
    this.count();
  }

  count() {
    // An empty list has nothing to choose.
    if (!this.all) return;
    const { rows } = this;
    const chosen = rows.filter((row) => row.checked).length;
    this.all.checked = chosen > 0 && chosen === rows.length;
    this.all.indeterminate = chosen > 0 && chosen < rows.length;
    for (const count of this.querySelectorAll('[data-count]')) {
      const text = count.dataset.count.replace('#', chosen);
      if (count.textContent !== text) count.textContent = text;
    }
  }
}

/** Short messages about what you just did: `document.querySelector('c-toasts').show('Saved')`. */
class Toasts extends HTMLElement {
  /** `action` is `{ label, run }`, and keeps the message until it's used or closed. */
  show(text, action) {
    const toast = document.createElement('div');
    toast.className = 'toast';
    const words = document.createElement('span');
    words.textContent = text;
    toast.append(words);
    if (action) {
      const button = document.createElement('button');
      button.type = 'button';
      button.textContent = action.label;
      button.addEventListener('click', () => {
        this.close(toast);
        action.run();
      });
      const close = this.querySelector('template').content.cloneNode(true);
      close.querySelector('button').addEventListener('click', () => this.close(toast));
      toast.append(button, close);
    } else {
      // Not while someone reads it with the pointer on it.
      let timer;
      const wait = () => (timer = setTimeout(() => this.close(toast), 5000));
      toast.addEventListener('pointerenter', () => clearTimeout(timer));
      toast.addEventListener('pointerleave', wait);
      wait();
    }
    // One at a time: the newest is the one that matters.
    for (const before of this.querySelectorAll('.toast')) before.remove();
    this.append(toast);
    return toast;
  }

  async close(toast) {
    toast.classList.add('is-leaving');
    await Promise.allSettled(toast.getAnimations().map(({ finished }) => finished));
    toast.remove();
  }
}

// A link that opens something once has its code after the `#`, which never leaves the browser by itself. This
// sends it on, and takes it out of the address and the history.
const fromAddress = document.querySelector('form[data-from-address]');
if (fromAddress) {
  const sendOn = () => {
    if (location.hash.length < 2) return;
    fromAddress.elements.code.value = location.hash.slice(1);
    history.replaceState(null, '', location.pathname);
    fromAddress.requestSubmit();
  };
  addEventListener('hashchange', sendOn);
  sendOn();
}

// A filter that asks for its list as soon as it's chosen. Without scripts there is a button.
// Its form has `autocomplete="off"`, so that what a browser fills in when someone goes back isn't taken for a choice.
const filters = [...document.querySelectorAll('select[data-send]')];
for (const select of filters) select.addEventListener('change', () => select.form.requestSubmit());
// What was chosen before this was here differs from what the server sent.
const sent = (select) => [...select.options].find((option) => option.defaultSelected) ?? select.options[0];
filters.find((select) => select.selectedOptions[0] !== sent(select))?.form.requestSubmit();

showTimes(document);

// A button with `data-copy` copies the field with that ID, and says so. Without scripts it isn't there.
for (const button of document.querySelectorAll('[data-copy]')) {
  if (!navigator.clipboard) continue;
  button.hidden = false;
  button.setAttribute('aria-live', 'polite');
  button.addEventListener('click', async () => {
    await navigator.clipboard.writeText(document.getElementById(button.dataset.copy).value);
    button.textContent = button.dataset.copied;
  });
}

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

customElements.define('c-menu', Menu);
customElements.define('c-tabs', Tabs);
customElements.define('c-list', List);
customElements.define('c-toasts', Toasts);

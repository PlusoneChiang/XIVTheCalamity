import i18n from '../i18n/index.ts';

let pending = Promise.resolve();

type NoticeKind = 'notice' | 'warning' | 'error';

export async function showAlert(message: string, options: { kind?: NoticeKind; title?: string } = {}): Promise<void> {
  await showNotice(message, options);
}

export function showConfirmation(message: string, title: string, confirm: string, cancel: string): Promise<boolean | null> {
  return showNotice(message, { title, confirm, cancel });
}

function showNotice(
  message: string,
  { kind = 'notice', title, confirm, cancel }: { kind?: NoticeKind; title?: string; confirm?: string; cancel?: string }
): Promise<boolean | null> {
  const closed = pending.then(() => new Promise<boolean | null>((resolve) => {
    const dialog = document.createElement('dialog');
    dialog.className = 'notice-dialog';
    dialog.dataset.kind = kind;
    if (kind !== 'notice') dialog.setAttribute('role', 'alertdialog');
    dialog.setAttribute('aria-labelledby', 'notice-dialog-title');
    dialog.setAttribute('aria-describedby', 'notice-dialog-message');

    const heading = document.createElement('h2');
    heading.id = 'notice-dialog-title';
    const icon = document.createElement('span');
    icon.className = 'notice-dialog-icon';
    icon.setAttribute('aria-hidden', 'true');
    icon.textContent = { notice: 'i', warning: '!', error: '×' }[kind];
    heading.append(icon, title ?? i18n.t(`dialog.${kind}`));

    const content = document.createElement('p');
    content.id = 'notice-dialog-message';
    content.textContent = message;

    const actions = document.createElement('form');
    actions.method = 'dialog';
    const acknowledge = document.createElement('button');
    acknowledge.type = 'submit';
    acknowledge.value = 'confirm';
    acknowledge.autofocus = !cancel;
    acknowledge.textContent = confirm ?? i18n.t('button.ok');
    if (cancel) {
      const back = document.createElement('button');
      back.type = 'submit';
      back.value = 'cancel';
      back.autofocus = true;
      back.textContent = cancel;
      actions.append(back);
    }
    actions.append(acknowledge);

    dialog.append(heading, content, actions);
    dialog.addEventListener('close', () => {
      dialog.remove();
      resolve(dialog.returnValue ? dialog.returnValue === 'confirm' : null);
    }, { once: true });
    document.body.append(dialog);
    dialog.showModal();
  }));
  pending = closed.then(() => {}, () => {});
  return closed;
}

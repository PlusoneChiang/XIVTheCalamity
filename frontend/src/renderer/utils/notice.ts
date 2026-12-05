import i18n from '../i18n/index.ts';

let pending = Promise.resolve();

type NoticeKind = 'notice' | 'warning' | 'error';

export function showAlert(
  message: string,
  { kind = 'notice', title }: { kind?: NoticeKind; title?: string } = {}
): Promise<void> {
  const closed = pending.then(() => new Promise<void>((resolve) => {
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
    acknowledge.autofocus = true;
    acknowledge.textContent = i18n.t('button.ok');
    actions.append(acknowledge);

    dialog.append(heading, content, actions);
    dialog.addEventListener('close', () => {
      dialog.remove();
      resolve();
    }, { once: true });
    document.body.append(dialog);
    dialog.showModal();
  }));
  pending = closed.catch(() => {});
  return closed;
}

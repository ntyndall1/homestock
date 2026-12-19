document.addEventListener('click', event => {
  const button = event.target.closest('[data-password-toggle]');
  if (!button) return;

  const input = button.closest('[data-password-field]')?.querySelector('input');
  if (!input) return;

  const visible = input.type === 'password';
  input.type = visible ? 'text' : 'password';
  button.setAttribute('aria-label', visible ? 'Hide password' : 'Show password');
  button.setAttribute('aria-pressed', String(visible));
  button.querySelector('[data-password-eye]').classList.toggle('hidden', visible);
  button.querySelector('[data-password-eye-off]').classList.toggle('hidden', !visible);
});

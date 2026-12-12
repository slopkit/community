// Sign-in, sign-up, codes, password reset and account settings, driven by
// clerk-js (ADR 0002). Every page loads clerk-js so the session token in the
// `__session` cookie stays fresh; screens with `data-auth` also wire their
// form here. Fields are found by `name`; Clerk's errors go on the matching
// vk-input or vk-otp, or into the screen's alert.

const clerk = window.Clerk;
const root = document.querySelector('[data-auth]');
const flow = root?.dataset.auth;
const next = root?.dataset.next || '/';


if (!clerk) {
  if (root) fail(new Error('Clerk did not load. Check your connection and reload the page.'));
} else {
  start().catch(fail);
}

async function start() {
  const options = flow === 'account' ? await accountOptions() : {};
  await clerk.load(options);
  if (!root) return;
  const setup = {
    'sign-in': signInScreen,
    'sign-in-code': signInCodeScreen,
    'sign-up': signUpScreen,
    'sign-up-verify': signUpVerifyScreen,
    'sign-up-finish': signUpFinishScreen,
    reset: resetScreen,
    'sso-callback': ssoCallbackScreen,
    account: accountScreen,
  }[flow];
  await setup?.();
}

// ---------- screens ----------

function signInScreen() {
  wireProviders();
  onSubmit(async () => {
    const attempt = await clerk.client.signIn.create({
      identifier: value('email'),
      password: field('password').value,
    });
    await finishSignIn(attempt);
  });
  action('email-code', async () => {
    const email = value('email');
    if (!email) return fieldError('email', 'Enter your email address first.');
    const attempt = await clerk.client.signIn.create({ identifier: email });
    const factor = attempt.supportedFirstFactors?.find((f) => f.strategy === 'email_code');
    if (!factor) throw new Error('This account cannot sign in with an email code. Use your password.');
    await attempt.prepareFirstFactor({ strategy: 'email_code', emailAddressId: factor.emailAddressId });
    go('/sign-in/code', { email });
  });
}

function signInCodeScreen() {
  const signIn = clerk.client.signIn;
  if (!signIn?.status) return startOver('/sign-in');
  onSubmit(async () => {
    const code = value('code');
    const attempt = signIn.status === 'needs_first_factor'
      ? await signIn.attemptFirstFactor({ strategy: 'email_code', code })
      : await signIn.attemptSecondFactor({ strategy: 'email_code', code });
    await finishSignIn(attempt);
  });
  action('resend', async () => {
    if (signIn.status === 'needs_first_factor') {
      const factor = signIn.supportedFirstFactors?.find((f) => f.strategy === 'email_code');
      await signIn.prepareFirstFactor({ strategy: 'email_code', emailAddressId: factor?.emailAddressId });
    } else {
      await sendSecondFactorCode(signIn);
    }
    notice('We sent a new code.');
  });
}

function signUpScreen() {
  wireProviders();
  onSubmit(async () => {
    const attempt = await clerk.client.signUp.create({
      username: value('username'),
      emailAddress: value('email'),
      password: field('password').value,
    });
    await finishSignUp(attempt);
  });
}

function signUpVerifyScreen() {
  const signUp = clerk.client.signUp;
  if (!signUp?.status) return startOver('/sign-up');
  // Email already verified (a reload after the code): just finish.
  if (!signUp.unverifiedFields?.includes('email_address')) return busy(null, () => finishSignUp(signUp));
  onSubmit(async () => {
    const attempt = await signUp.attemptEmailAddressVerification({ code: value('code') });
    await finishSignUp(attempt);
  });
  action('resend', async () => {
    await signUp.prepareEmailAddressVerification({ strategy: 'email_code' });
    notice('We sent a new code.');
  });
}

function signUpFinishScreen() {
  const signUp = clerk.client.signUp;
  if (!signUp?.status) return startOver('/sign-up');
  onSubmit(async () => {
    const attempt = await signUp.update({ username: value('username') });
    await finishSignUp(attempt);
  });
}

function resetScreen() {
  const step = root.querySelector('[data-step="code"]');
  const submit = root.querySelector('button[type="submit"]');
  onSubmit(async () => {
    if (step.hidden) {
      await clerk.client.signIn.create({
        strategy: 'reset_password_email_code',
        identifier: value('email'),
      });
      field('email').readOnly = true;
      step.hidden = false;
      submit.textContent = submit.dataset.labelCode;
      setSubtitle('Enter the code we emailed you and choose a new password.');
      field('code').focus();
      return;
    }
    let attempt = await clerk.client.signIn.attemptFirstFactor({
      strategy: 'reset_password_email_code',
      code: value('code'),
    });
    if (attempt.status === 'needs_new_password') {
      attempt = await attempt.resetPassword({
        password: field('password').value,
        signOutOfOtherSessions: true,
      });
    }
    await finishSignIn(attempt);
  });
}

async function ssoCallbackScreen() {
  await clerk.handleRedirectCallback({
    signInUrl: link('/sign-in'),
    signUpUrl: link('/sign-up'),
    continueSignUpUrl: link('/sign-up/finish'),
    signInFallbackRedirectUrl: next,
    signUpFallbackRedirectUrl: next,
  });
}

/** A key, in Clerk's menu-icon size and colour. */
const KEY_ICON = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="7.5" cy="15.5" r="4.5"/><path d="m10.7 12.3 9.8-9.8M17 6l3 3M14 9l2 2"/></svg>';

function accountScreen() {
  const mount = document.getElementById('user-profile');
  mount.replaceChildren();
  clerk.mountUserProfile(mount, {
    appearance: appearance(),
    // The hub's own settings pages, as links in the profile's left menu.
    customPages: [
      {
        label: 'API keys',
        url: '/account/api-keys',
        mountIcon: (el) => { el.innerHTML = KEY_ICON; },
        unmountIcon: (el) => { el.innerHTML = ''; },
      },
    ],
  });
  action('sign-out', () => clerk.signOut({ redirectUrl: '/' }));
}

// ---------- shared steps ----------

/** Signs in once Clerk says the attempt is complete, or asks for the code a
 *  new device needs. */
async function finishSignIn(attempt) {
  attempt = await protect(attempt);
  if (attempt.status === 'complete') return activate(attempt.createdSessionId);
  if (attempt.status === 'needs_second_factor' || attempt.status === 'needs_client_trust') {
    await sendSecondFactorCode(attempt);
    return go('/sign-in/code', { email: attempt.identifier || value('email') || '' });
  }
  throw new Error(`Clerk asked for a step the hub does not offer (${attempt.status}).`);
}

async function sendSecondFactorCode(attempt) {
  const factor = attempt.supportedSecondFactors?.find((f) => f.strategy === 'email_code');
  if (!factor) throw new Error('Clerk asked for a second step the hub does not offer.');
  await attempt.prepareSecondFactor({ strategy: 'email_code', emailAddressId: factor.emailAddressId });
}

/** Moves a sign-up on: verify the email, ask for a username, or finish. */
async function finishSignUp(attempt) {
  attempt = await protect(attempt);
  if (attempt.status === 'complete') return activate(attempt.createdSessionId);
  if (attempt.unverifiedFields?.includes('email_address')) {
    await attempt.prepareEmailAddressVerification({ strategy: 'email_code' });
    return go('/sign-up/verify', { email: attempt.emailAddress || '' });
  }
  if (attempt.missingFields?.includes('username')) return go('/sign-up/finish');
  throw new Error(`Clerk still needs: ${(attempt.missingFields || []).join(', ') || attempt.status}.`);
}

/** Runs Clerk Protect's challenges (bot checks) until the attempt has none
 *  left, the way Clerk's own components do: load the challenge module, let it
 *  draw into the captcha box, and submit its proof token. */
async function protect(attempt) {
  let reloads = 0;
  while (attempt.protectCheck) {
    const check = attempt.protectCheck;
    if (check.expiresAt && check.expiresAt < Date.now()) {
      if (reloads++ >= 2) throw new Error('The security check expired. Start again.');
      attempt = await attempt.reload();
      continue;
    }
    const box = document.getElementById('clerk-captcha');
    const challenge = await import(check.sdkUrl);
    const proofToken = await challenge.default(box, {
      token: check.token,
      uiHints: check.uiHints,
      setWidgetVisible: (visible) => { box.hidden = !visible; },
    });
    box.hidden = true;
    attempt = await attempt.submitProtectCheck({ proofToken });
  }
  return attempt;
}

async function activate(session) {
  await clerk.setActive({ session });
  location.assign(next);
}

function wireProviders() {
  for (const button of root.querySelectorAll('[data-provider]')) {
    button.addEventListener('click', () => busy(button, async () => {
      const strategy = button.dataset.provider;
      if (strategy === 'web3_metamask_signature') {
        if (!window.ethereum) throw new Error('MetaMask is not installed in this browser.');
        await clerk.authenticateWithMetamask({
          redirectUrl: absolute(next),
          signUpContinueUrl: absolute(link('/sign-up/finish')),
        });
        return;
      }
      await clerk.client.signIn.authenticateWithRedirect({
        strategy,
        redirectUrl: absolute(link('/sso-callback')),
        redirectUrlComplete: absolute(next),
        continueSignUpUrl: absolute(link('/sign-up/finish')),
      });
    }));
  }
}

async function accountOptions() {
  await loadScript(root.dataset.clerkUi);
  return { ui: { ClerkUI: window.__internal_ClerkUICtor }, appearance: appearance() };
}

/** Clerk's components in the hub's colours, read from the theme tokens. */
function appearance() {
  const css = getComputedStyle(document.documentElement);
  const token = (name) => css.getPropertyValue(name).trim() || undefined;
  return {
    variables: {
      colorPrimary: token('--vk-color-primary'),
      colorPrimaryForeground: token('--vk-color-on-primary'),
      colorBackground: token('--vk-color-surface'),
      colorForeground: token('--vk-color-text'),
      colorMutedForeground: token('--vk-color-text-muted'),
      colorMuted: token('--vk-color-surface-sunken'),
      colorInput: token('--vk-color-surface-sunken'),
      colorInputForeground: token('--vk-color-text'),
      colorBorder: token('--vk-color-border'),
      colorDanger: token('--vk-color-danger'),
      colorSuccess: token('--vk-color-success'),
      colorWarning: token('--vk-color-warning'),
      colorNeutral: token('--vk-color-text'),
      fontFamily: token('--vk-font-family'),
      borderRadius: token('--vk-radius-md'),
    },
    elements: {
      rootBox: { width: '100%' },
      cardBox: { width: '100%', maxWidth: '100%', boxShadow: 'none', border: `1px solid ${token('--vk-color-border')}` },
      badge: { color: token('--vk-color-text-secondary'), borderColor: token('--vk-color-border-strong') },
    },
  };
}

// ---------- form plumbing ----------

function field(name) {
  return root.querySelector(`[name="${name}"]`);
}

function value(name) {
  return field(name)?.value.trim() ?? '';
}

function onSubmit(handler) {
  const form = root.querySelector('form');
  form.addEventListener('submit', (event) => {
    event.preventDefault();
    const button = event.submitter || form.querySelector('button[type="submit"]');
    busy(button, handler);
  });
}

function action(name, handler) {
  for (const button of root.querySelectorAll(`[data-action="${name}"]`)) {
    button.addEventListener('click', () => busy(button, handler));
  }
}

/** Runs `handler` with `button` showing progress, and shows what failed. */
async function busy(button, handler) {
  const wrapper = button?.closest('vk-button');
  clearErrors();
  wrapper?.setAttribute('loading', '');
  if (button) button.disabled = true;
  try {
    await handler();
  } catch (error) {
    fail(error);
  } finally {
    wrapper?.removeAttribute('loading');
    if (button) button.disabled = false;
  }
}

const FIELD_FOR_PARAM = {
  identifier: 'email',
  email_address: 'email',
  emailAddress: 'email',
  password: 'password',
  username: 'username',
  code: 'code',
};

function fail(error) {
  console.error(error);
  const errors = error?.errors?.length ? error.errors : [{ longMessage: error?.message }];
  const general = [];
  for (const item of errors) {
    const message = item.longMessage || item.message || 'Something went wrong. Try again.';
    const name = FIELD_FOR_PARAM[item.meta?.paramName];
    if (!(name && fieldError(name, message))) general.push(message);
  }
  if (general.length) showAlert(general.join(' '), 'danger');
}

function fieldError(name, message) {
  const wrapper = field(name)?.closest('vk-input, vk-otp');
  if (!wrapper) return false;
  wrapper.setAttribute('error', message);
  field(name).focus();
  return true;
}

function clearErrors() {
  root?.querySelectorAll('vk-input[error], vk-otp[error]').forEach((el) => el.removeAttribute('error'));
  const alert = root?.querySelector('[data-auth-error]');
  if (alert) alert.hidden = true;
}

function showAlert(message, variant) {
  const alert = root?.querySelector('[data-auth-error]');
  if (!alert) return;
  alert.setAttribute('variant', variant);
  alert.textContent = message;
  alert.hidden = false;
}

function notice(message) {
  showAlert(message, 'success');
}

function setSubtitle(text) {
  const subtitle = root.querySelector('[data-auth-subtitle]');
  if (subtitle) subtitle.textContent = text;
}

function startOver(path) {
  showAlert('This step has expired. Start again.', 'warning');
  root.querySelector('form')?.setAttribute('inert', '');
  setTimeout(() => go(path), 2500);
}

/** `path` keeping the page to return to. */
function link(path, extra = {}) {
  const query = new URLSearchParams(extra);
  if (next !== '/') query.set('redirect_url', next);
  const qs = query.toString();
  return qs ? `${path}?${qs}` : path;
}

function go(path, extra) {
  location.assign(link(path, extra));
}

function absolute(path) {
  return new URL(path, location.origin).href;
}

function loadScript(src) {
  return new Promise((resolve, reject) => {
    const script = document.createElement('script');
    script.src = src;
    script.crossOrigin = 'anonymous';
    script.async = true;
    script.onload = resolve;
    script.onerror = () => reject(new Error('Clerk account settings did not load.'));
    document.head.append(script);
  });
}


import { showAlert } from '../../utils/notice.ts';
/**
 * Account Management UI Module
 * Handles account dropdown, password toggle, and OTP management
 */

import { requireElement } from '../../utils/dom.ts';
import { getSavedAccounts, getAccount, deleteAccount, getDecryptedPassword, hasOTPSecret, getDecryptedOTPSecret, saveOTPSecret, getAutoFillOTP, saveAutoFillOTP, getLastUsedAccount, getBoundProfile, initializeAccountProfileBindings } from '../../utils/credentialsStore.ts';
import { generateTOTP, getRemainingSeconds, isValidTOTPSecret } from '../../utils/totp.ts';
import i18n from '../../i18n/index.ts';

// State
let otpInterval: number | null = null;
let currentEmail = '';
let currentActiveProfile = 'default';

// Track auto-filled fields for reCaptcha consideration
// When all fields are auto-filled, we require user interaction (click login button)
export const autoFilledFields = {
  email: false,
  password: false,
  otp: false
};

/**
 * Reset auto-filled state for a specific field
 */
export function clearAutoFilledState(field: 'email' | 'password' | 'otp') {
  if (field in autoFilledFields) {
    autoFilledFields[field] = false;
  }
}

/**
 * Check if all fields are auto-filled
 */
export function isAllAutoFilled() {
  return autoFilledFields.email && autoFilledFields.password && autoFilledFields.otp;
}

/**
 * Initialize account management UI
 */
export async function initAccountManagement() {
  console.log('[AccountManagement] Initializing...');
  
  // Bind event listeners
  bindAccountDropdown();
  bindPasswordToggle();
  bindOTPAutoFill();
  bindEmailChange();
  bindOTPSecretConfirm();
  
  // Subscribe to config-changed to keep currentActiveProfile in sync
  window.xivtc.events.on('config-changed', async () => {
    try {
      const res = await window.xivtc.backend.call('/api/config/profiles', { method: 'GET' });
      if (res.ok && res.data) {
        const result = res.data.success ? res.data.data : res.data;
        currentActiveProfile = result.active || 'default';
        console.log('[AccountManagement] Synced currentActiveProfile to:', currentActiveProfile);
      }
    } catch (e) {
      console.error('[AccountManagement] Failed to sync currentActiveProfile on config-changed:', e);
    }
  });

  // Load saved accounts
  await loadAccountDropdown();
  
  // Auto-fill last used account
  await autoFillLastUsedAccount();
  
  console.log('[AccountManagement] Initialized');
}

/**
 * Bind account dropdown events
 */
function bindAccountDropdown() {
  const btn = requireElement('#accountDropdownBtn');
  const dropdown = requireElement('#accountDropdown');
  
  btn.addEventListener('click', (e) => {
    e.stopPropagation();
    const isVisible = dropdown.style.display === 'block';
    dropdown.style.display = isVisible ? 'none' : 'block';
    if (!isVisible) {
      loadAccountDropdown();
    }
  });
  
  // Close dropdown when clicking outside
  document.addEventListener('click', () => {
    dropdown.style.display = 'none';
  });
}

/**
 * Load and display saved accounts in dropdown
 */
async function loadAccountDropdown() {
  const dropdown = requireElement('#accountDropdown');
  const accounts = await getSavedAccounts();
  
  if (accounts.length === 0) {
    dropdown.innerHTML = `<div class="dropdown-empty">${i18n.t('account.no_saved')}</div>`;
    return;
  }
  
  dropdown.innerHTML = accounts.map(account => `
    <div class="dropdown-item" data-email="${account.email}">
      <span>${account.email}</span>
      <button class="delete-btn" data-email="${account.email}">${i18n.t('button.delete')}</button>
    </div>
  `).join('');
  
  // Bind click events
  dropdown.querySelectorAll<HTMLElement>('.dropdown-item').forEach(item => {
    item.addEventListener('click', async (e) => {
      if (e.target instanceof HTMLElement && e.target.classList.contains('delete-btn')) {
        e.stopPropagation();
        const email = e.target.dataset.email;
        if (!email) return;
        if (confirm(i18n.t('account.delete_confirm', { email }))) {
          deleteAccount(email);
          loadAccountDropdown();
        }
      } else {
        const email = item.dataset.email;
        if (!email) return;
        await selectAccount(email);
        dropdown.style.display = 'none';
      }
    });
  });
}

/**
 * Select and fill account
 * @param {string} email - The email to select
 * @param {boolean} isStartup - Whether this is called during startup (affects focus behavior)
 */
async function selectAccount(email: string, isStartup = false) {
  // Reset auto-filled states
  autoFilledFields.email = false;
  autoFilledFields.password = false;
  autoFilledFields.otp = false;
  
  // Fill email
  requireElement<HTMLInputElement>('#email').value = email;
  currentEmail = email;
  autoFilledFields.email = true;

  // Save active email to localStorage for settings page access
  localStorage.setItem('activeAccountEmail', email);
  
  // Switch profile if not startup
  if (!isStartup) {
    await switchProfileForAccount(email);
  }
  
  // Fill password and set remember checkbox
  const password = await getDecryptedPassword(email);
  const rememberCheckbox = requireElement<HTMLInputElement>('#rememberPassword');
  const passwordInput = requireElement<HTMLInputElement>('#password');
  
  if (password) {
    passwordInput.value = password;
    rememberCheckbox.checked = true;
    autoFilledFields.password = true;
  } else {
    passwordInput.value = '';
    rememberCheckbox.checked = false;
  }
  
  // Check and set auto-fill OTP checkbox
  const autoFill = await getAutoFillOTP(email);
  const checkbox = requireElement<HTMLInputElement>('#autoFillOTP');
  checkbox.checked = autoFill;
  
  // If auto-fill is enabled, start OTP
  if (autoFill) {
    await handleAutoFillOTPChange();
  }
  
  // Handle focus based on what was auto-filled (only on startup)
  if (isStartup) {
    setTimeout(() => {
      if (!autoFilledFields.password) {
        // Only email filled, focus password
        passwordInput.focus();
      } else if (!autoFilledFields.otp) {
        // Email and password filled, focus OTP
        document.getElementById('otp')?.focus();
      }
      // If all filled, don't focus anything (force user to click login for reCaptcha)
    }, 100);
  }
}

/**
 * Auto-fill last used account on startup
 */
async function autoFillLastUsedAccount() {
  try {
    const lastEmail = await getLastUsedAccount();
    
    // Fetch active profile from backend to initialize bindings
    let activeProfile = 'default';
    try {
      const res = await window.xivtc.backend.call('/api/config/profiles', { method: 'GET' });
      if (res.ok && res.data) {
        const result = res.data.success ? res.data.data : res.data;
        activeProfile = result.active || 'default';
      }
    } catch (e) {
      console.error('[AccountManagement] Failed to fetch active profile on startup:', e);
    }
    
    currentActiveProfile = activeProfile;
    const targetProfileToSwitch = await initializeAccountProfileBindings(activeProfile);
    
    if (targetProfileToSwitch) {
      console.log(`[AccountManagement] Startup active profile mismatch. Switching launcher active profile to: ${targetProfileToSwitch}`);
      const switchResponse = await window.xivtc.backend.call('/api/config/profiles/switch', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ name: targetProfileToSwitch })
      });
      if (switchResponse.ok) {
        currentActiveProfile = targetProfileToSwitch;
        await window.xivtc.events.send('config-changed', { gamePathChanged: true });
      }
    }
    
    if (lastEmail) {
      localStorage.setItem('activeAccountEmail', lastEmail);
      await selectAccount(lastEmail, true); // isStartup = true for focus handling
    }
  } catch (error) {
    console.error('[AccountManagement] Failed to auto-fill last account:', error);
  }
}

/**
 * Switch active profile based on account binding
 */
async function switchProfileForAccount(email: string) {
  try {
    const targetProfile = await getBoundProfile(email);
    console.log(`[AccountManagement] Account ${email} is bound to profile ${targetProfile}`);
    if (targetProfile !== currentActiveProfile) {
      console.log(`[AccountManagement] Switching active profile to: ${targetProfile}`);
      const switchResponse = await window.xivtc.backend.call('/api/config/profiles/switch', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ name: targetProfile })
      });
      
      if (switchResponse.ok) {
        currentActiveProfile = targetProfile;
        console.log(`[AccountManagement] Active profile switched successfully to ${targetProfile}`);
        // Broadcast config-changed to update language/theme/game path
        await window.xivtc.events.send('config-changed', {
          gamePathChanged: true
        });
      } else {
        console.error('[AccountManagement] Failed to switch active profile:', switchResponse.statusText);
      }
    }
  } catch (error) {
    console.error('[AccountManagement] Error switching profile for account:', error);
  }
}

/**
 * Bind password toggle (show/hide)
 */
function bindPasswordToggle() {
  const btn = requireElement('#passwordToggleBtn');
  const input = requireElement<HTMLInputElement>('#password');
  const eyeIcon = requireElement<HTMLElement>('.eye-icon', btn);
  const eyeSlashIcon = requireElement<HTMLElement>('.eye-slash-icon', btn);
  
  // Mouse/touch events for "hold to show"
  const showPassword = () => {
    input.type = 'text';
    eyeIcon.style.display = 'block';         // Show open eye
    eyeSlashIcon.style.display = 'none';     // Hide slashed eye
  };
  
  const hidePassword = () => {
    input.type = 'password';
    eyeIcon.style.display = 'none';          // Hide open eye
    eyeSlashIcon.style.display = 'block';    // Show slashed eye
  };
  
  btn.addEventListener('mousedown', showPassword);
  btn.addEventListener('mouseup', hidePassword);
  btn.addEventListener('mouseleave', hidePassword);
  btn.addEventListener('touchstart', showPassword);
  btn.addEventListener('touchend', hidePassword);
  btn.addEventListener('touchcancel', hidePassword);  // Also handle touch cancel
}

/**
 * Bind auto-fill OTP checkbox
 */
function bindOTPAutoFill() {
  const checkbox = requireElement('#autoFillOTP');
  checkbox.addEventListener('change', handleAutoFillOTPChange);
}

/**
 * Handle auto-fill OTP checkbox change
 */
export async function handleAutoFillOTPChange() {
  const checkbox = requireElement<HTMLInputElement>('#autoFillOTP');
  const otpSecretGroup = requireElement('#otpSecretGroup');
  const otpInput = requireElement<HTMLInputElement>('#otp');
  const email = requireElement<HTMLInputElement>('#email').value.trim();
  
  if (!checkbox.checked) {
    // Disable auto-fill
    stopOTPTimer();
    otpSecretGroup.style.display = 'none';
    otpSecretGroup.classList.remove('expanded');
    otpInput.value = '';
    otpInput.readOnly = false;
    return;
  }
  
  if (!email) {
    void showAlert('請先輸入帳號', { kind: 'warning' });
    checkbox.checked = false;
    return;
  }
  
  // Check if account has OTP secret
  const hasSecret = await hasOTPSecret(email);
  
  if (hasSecret) {
    // Has OTP secret, start auto-fill
    otpInput.readOnly = true;
    await startOTPAutoFill(email);
  } else {
    // No OTP secret, show input field
    otpSecretGroup.style.display = 'block';
    setTimeout(() => otpSecretGroup.classList.add('expanded'), 10);
    otpInput.readOnly = false;
  }
}

/**
 * Start OTP auto-fill
 */
async function startOTPAutoFill(email: string) {
  const otpSecret = await getDecryptedOTPSecret(email);
  if (!otpSecret) {
    console.error('[AccountManagement] No OTP secret found');
    void showAlert('無法讀取 OTP 金鑰', { kind: 'error' });
    return;
  }
  
  const otpInput = requireElement<HTMLInputElement>('#otp');
  const timer = requireElement('#otpTimer');
  
  // Set OTP input to readonly
  otpInput.readOnly = true;
  
  // Mark OTP as auto-filled
  autoFilledFields.otp = true;
  
  // Update OTP function
  const updateOTP = async () => {
    try {
      const code = await generateTOTP(otpSecret);
      otpInput.value = code;
      
      const remaining = getRemainingSeconds();
      updateTimerDisplay(remaining);
    } catch (error) {
      console.error('[AccountManagement] Failed to generate OTP:', error);
      stopOTPTimer();
      void showAlert('OTP 生成失敗，請檢查金鑰是否正確', { kind: 'error' });
    }
  };
  
  // Clear existing interval (don't hide timer)
  if (otpInterval) {
    clearInterval(otpInterval);
    otpInterval = null;
  }
  
  // Show timer by removing hidden class
  timer.classList.remove('hidden');
  
  // Update immediately
  await updateOTP();
  
  // Update every second
  otpInterval = setInterval(updateOTP, 1000);
}

/**
 * Stop OTP timer
 */
function stopOTPTimer() {
  if (otpInterval) {
    clearInterval(otpInterval);
    otpInterval = null;
  }
  
  document.getElementById('otpTimer')?.classList.add('hidden');
}

/**
 * Update timer display
 */
function updateTimerDisplay(seconds: number) {
  const timerText = document.querySelector('.timer-text');
  const timerProgress = document.querySelector<SVGElement>('.timer-progress');
  
  if (timerText) {
    timerText.textContent = String(seconds);
  }
  
  if (timerProgress) {
    const circumference = 2 * Math.PI * 16; // radius = 16
    const progress = (seconds / 30) * circumference;
    timerProgress.style.strokeDasharray = String(circumference);
    timerProgress.style.strokeDashoffset = String(circumference - progress);
  }
}

/**
 * Bind email input change
 */
function bindEmailChange() {
  const emailInput = requireElement<HTMLInputElement>('#email');
  emailInput.addEventListener('change', async () => {
    const email = emailInput.value.trim();
    const previousEmail = currentEmail;
    
    // Only reset if email actually changed
    if (email !== previousEmail) {
      currentEmail = email;
      localStorage.setItem('activeAccountEmail', email);
      
      // Reset password and OTP
      requireElement<HTMLInputElement>('#password').value = '';
      requireElement<HTMLInputElement>('#otp').value = '';
      
      // Uncheck autoFillOTP - this will trigger handleAutoFillOTPChange and stop timer
      const checkbox = requireElement<HTMLInputElement>('#autoFillOTP');
      checkbox.checked = false;
      await handleAutoFillOTPChange();
      
      // Uncheck rememberPassword initially
      const rememberCheckbox = requireElement<HTMLInputElement>('#rememberPassword');
      rememberCheckbox.checked = false;
      
      // Try to load account data
      const account = await getAccount(email);
      if (account) {
        await switchProfileForAccount(email);
        const password = await getDecryptedPassword(email);
        if (password) {
          requireElement<HTMLInputElement>('#password').value = password;
          rememberCheckbox.checked = true;
        }
      }
      
      // Check if has OTP secret
      const hasSecret = await hasOTPSecret(email);
      if (hasSecret) {
        checkbox.checked = true;
        await handleAutoFillOTPChange();
      }
    }
  });
}

/**
 * Bind OTP secret confirm button
 */
function bindOTPSecretConfirm() {
  const btn = requireElement('#confirmOTPSecretBtn');
  btn.addEventListener('click', handleOTPSecretConfirm);
}

/**
 * Handle OTP secret confirmation
 */
async function handleOTPSecretConfirm() {
  const email = requireElement<HTMLInputElement>('#email').value.trim();
  const otpSecretInput = requireElement<HTMLInputElement>('#otpSecret');
  const otpSecret = otpSecretInput.value.trim();
  
  if (!email) {
    void showAlert('請先輸入帳號', { kind: 'warning' });
    return;
  }
  
  if (!otpSecret) {
    void showAlert('請輸入 OTP 金鑰', { kind: 'warning' });
    return;
  }
  
  if (!isValidTOTPSecret(otpSecret)) {
    void showAlert('OTP 金鑰格式錯誤，請輸入正確的 Base32 格式金鑰', { kind: 'warning' });
    return;
  }
  
  // Save OTP secret
  const success = await saveOTPSecret(email, otpSecret);
  
  if (!success) {
    void showAlert('保存 OTP 金鑰失敗', { kind: 'error' });
    return;
  }
  
  // Collapse OTP secret input area
  const otpSecretGroup = requireElement('#otpSecretGroup');
  otpSecretGroup.classList.remove('expanded');
  setTimeout(() => {
    otpSecretGroup.style.display = 'none';
    otpSecretInput.value = '';
  }, 300);
  
  // Start auto-fill OTP
  await startOTPAutoFill(email);
}

/**
 * Get OTP secret input value
 * @returns {string|null}
 */
export function getOTPSecretInput() {
  const otpSecretGroup = requireElement('#otpSecretGroup');
  if (otpSecretGroup.classList.contains('expanded')) {
    const input = requireElement<HTMLInputElement>('#otpSecret');
    const secret = input.value.trim();
    
    if (!secret) return null;
    
    if (!isValidTOTPSecret(secret)) {
      void showAlert('OTP 金鑰格式錯誤，請輸入正確的 Base32 格式金鑰', { kind: 'warning' });
      return null;
    }
    
    return secret;
  }
  
  return null;
}

/**
 * Cleanup on page unload
 */
export function cleanupAccountManagement() {
  stopOTPTimer();
  window.xivtc.events.off('config-changed');
}

/**
 * Refresh current account state (e.g., after OTP secret cleared from settings)
 * Re-checks OTP secret availability and updates auto-fill accordingly
 */
export async function refreshAccountState() {
  const email = requireElement<HTMLInputElement>('#email').value.trim();
  if (!email) return;

  const checkbox = requireElement<HTMLInputElement>('#autoFillOTP');
  if (!checkbox.checked) return;

  const hasSecret = await hasOTPSecret(email);
  if (!hasSecret) {
    // OTP secret was cleared, reset auto-fill
    checkbox.checked = false;
    await handleAutoFillOTPChange();
    console.log('[AccountManagement] OTP auto-fill disabled: secret was cleared');
  }
}

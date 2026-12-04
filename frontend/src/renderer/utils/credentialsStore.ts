/**
 * Credentials Storage Manager
 * Manages saved accounts with encrypted passwords and OTP secrets in a unified storage
 */

import { encryptText, decryptText } from './crypto.ts';
import { getEncryptionKey } from './keyManager.ts';

const CREDENTIALS_TYPE = 'credentials';

type StoredAccount = {
  email: string;
  password?: string | null;
  otpSecret?: string | null;
  savedAt: number;
  lastUsedAt?: number;
  autoFillOTP?: boolean;
  boundProfile?: string;
};
type CredentialStore = Record<string, StoredAccount>;

// Legacy Key Derivation (using the old, buggy salt mapping for backward compatibility during migration)
async function legacyDeriveKey(password: string, salt: string) {
  const encoder = new TextEncoder();
  const passwordBuffer = encoder.encode(password);
  const saltBuffer = encoder.encode(salt);
  
  const keyMaterial = await crypto.subtle.importKey(
    'raw',
    passwordBuffer,
    { name: 'PBKDF2' },
    false,
    ['deriveBits', 'deriveKey']
  );
  
  return crypto.subtle.deriveKey(
    {
      name: 'PBKDF2',
      salt: saltBuffer,
      iterations: 100000,
      hash: 'SHA-256'
    },
    keyMaterial,
    { name: 'AES-GCM', length: 256 },
    false,
    ['encrypt', 'decrypt']
  );
}

// Legacy Decrypt (using the old, buggy salt mapping for backward compatibility during migration)
async function legacyDecryptText(encryptedBase64: string, password: string) {
  const combined = Uint8Array.from(atob(encryptedBase64), c => c.charCodeAt(0));
  const salt = combined.slice(0, 16);
  const iv = combined.slice(16, 28);
  const encrypted = combined.slice(28);
  
  const saltStr = Array.from(salt).map(b => String.fromCharCode(b)).join('');
  const key = await legacyDeriveKey(password, saltStr);
  
  const decrypted = await crypto.subtle.decrypt(
    { name: 'AES-GCM', iv: iv },
    key,
    encrypted
  );
  
  const decoder = new TextDecoder();
  return decoder.decode(decrypted);
}

let migrationPromise: Promise<void> | null = null;

/**
 * Migration helper to convert legacy passwords.json and otp_secrets.json to credentials.json
 */
async function migrateCredentials() {
  try {
    const passwordsType = 'legacyPasswords';
    const otpSecretsType = 'legacyOtpSecrets';
    
    // Check if legacy passwords.json exists
    const passwordsResult = await window.xivtc.storage.load(passwordsType);
    if (!passwordsResult.success || !passwordsResult.data) {
      // No legacy passwords.json found, check if legacy otp_secrets.json exists alone
      const otpCheck = await window.xivtc.storage.load(otpSecretsType);
      if (!otpCheck.success || !otpCheck.data) {
        return; // No legacy files exist, skip migration
      }
    }
    
    console.log('[CredentialsStore] Legacy credentials files found. Starting migration...');
    
    const legacyPasswords = passwordsResult.data || {};
    
    let legacyOtpSecrets: Record<string, { otpSecret?: string; autoFillOTP?: boolean; savedAt?: number; lastUsedAt?: number }> = {};
    const otpResult = await window.xivtc.storage.load(otpSecretsType);
    if (otpResult.success && otpResult.data) {
      legacyOtpSecrets = otpResult.data;
    }
    
    // Create backup copies of the legacy files first
    await window.xivtc.storage.save('legacyPasswordsBackup', legacyPasswords);
    if (Object.keys(legacyOtpSecrets).length > 0) {
      await window.xivtc.storage.save('legacyOtpSecretsBackup', legacyOtpSecrets);
    }
    
    const masterPassword = await getEncryptionKey();
    const migratedStore: CredentialStore = {};
    
    // Decrypt and migrate accounts from legacy passwords
    for (const email of Object.keys(legacyPasswords)) {
      const pRecord = legacyPasswords[email];
      const oRecord = legacyOtpSecrets[email];
      
      let decryptedPassword = null;
      let decryptedOtpSecret = null;
      
      if (pRecord.password) {
        try {
          decryptedPassword = await legacyDecryptText(pRecord.password, masterPassword);
        } catch (err) {
          console.error(`[CredentialsStore] Failed to decrypt legacy password for ${email}:`, err);
        }
      }
      
      if (oRecord && oRecord.otpSecret) {
        try {
          decryptedOtpSecret = await legacyDecryptText(oRecord.otpSecret, masterPassword);
        } catch (err) {
          console.error(`[CredentialsStore] Failed to decrypt legacy OTP secret for ${email}:`, err);
        }
      }
      
      let newEncryptedPassword = null;
      let newEncryptedOtpSecret = null;
      
      if (decryptedPassword) {
        newEncryptedPassword = await encryptText(decryptedPassword, masterPassword);
      }
      if (decryptedOtpSecret) {
        newEncryptedOtpSecret = await encryptText(decryptedOtpSecret, masterPassword);
      }
      
      migratedStore[email] = {
        email,
        password: newEncryptedPassword,
        otpSecret: newEncryptedOtpSecret,
        autoFillOTP: oRecord ? (oRecord.autoFillOTP ?? true) : false,
        savedAt: pRecord.savedAt || Date.now(),
        lastUsedAt: pRecord.lastUsedAt || pRecord.savedAt || Date.now()
      };
    }
    
    // Decrypt and migrate orphaned legacy OTP secrets
    for (const email of Object.keys(legacyOtpSecrets)) {
      if (!migratedStore[email]) {
        const oRecord = legacyOtpSecrets[email];
        let decryptedOtpSecret = null;
        if (oRecord.otpSecret) {
          try {
            decryptedOtpSecret = await legacyDecryptText(oRecord.otpSecret, masterPassword);
          } catch (err) {
            console.error(`[CredentialsStore] Failed to decrypt legacy orphaned OTP secret for ${email}:`, err);
          }
        }
        
        let newEncryptedOtpSecret = null;
        if (decryptedOtpSecret) {
          newEncryptedOtpSecret = await encryptText(decryptedOtpSecret, masterPassword);
        }
        
        migratedStore[email] = {
          email,
          password: null,
          otpSecret: newEncryptedOtpSecret,
          autoFillOTP: oRecord.autoFillOTP ?? true,
          savedAt: oRecord.savedAt || Date.now(),
          lastUsedAt: oRecord.savedAt || Date.now()
        };
      }
    }
    
    // Load and merge with any existing credentials.json
    const credentialsType = CREDENTIALS_TYPE;
    const existingResult = await window.xivtc.storage.load(credentialsType);
    let finalStore = {};
    if (existingResult.success && existingResult.data) {
      finalStore = existingResult.data;
    }
    
    finalStore = { ...migratedStore, ...finalStore };
    
    const saveResult = await window.xivtc.storage.save(credentialsType, finalStore);
    if (saveResult.success) {
      console.log('[CredentialsStore] Migration successful. Cleaning up legacy files...');
      await window.xivtc.storage.delete(passwordsType);
      await window.xivtc.storage.delete(otpSecretsType);
      console.log('[CredentialsStore] Cleanup complete.');
    } else {
      console.error('[CredentialsStore] Migration failed to save new store.');
    }
  } catch (error) {
    console.error('[CredentialsStore] Migration error:', error);
  }
}

// Auto-trigger migration on import
migrationPromise = (async () => {
  try {
    await migrateCredentials();
  } catch (error) {
    console.error('[CredentialsStore] Auto-migration failed:', error);
  } finally {
    migrationPromise = null;
  }
})();

/**
 * Load store data, waiting for migration if in progress
 */
async function loadStore() {
  if (migrationPromise) {
    await migrationPromise;
  }
  
  let store: CredentialStore = {};
  try {
    const result = await window.xivtc.storage.load(CREDENTIALS_TYPE);
    if (result.success && result.data) {
      store = result.data;
    }
  } catch (error) {
    console.error('[CredentialsStore] Load store failed:', error);
  }
  return store;
}

/**
 * Save store data
 */
async function saveStore(store: CredentialStore) {
  try {
    const result = await window.xivtc.storage.save(CREDENTIALS_TYPE, store);
    return result.success;
  } catch (error) {
    console.error('[CredentialsStore] Save store failed:', error);
    return false;
  }
}

/**
 * Get all saved account emails (that have passwords)
 * @returns {Promise<string[]>}
 */
export async function getSavedAccounts() {
  try {
    const store = await loadStore();
    return Object.keys(store)
      .filter(email => !!store[email].password)
      .map(email => ({
        email,
        savedAt: store[email].savedAt,
        lastUsedAt: store[email].lastUsedAt || store[email].savedAt
      }));
  } catch (error) {
    console.error('[CredentialsStore] Failed to get saved accounts:', error);
    return [];
  }
}

/**
 * Get last used account based on lastUsedAt timestamp
 * @returns {Promise<string|null>}
 */
export async function getLastUsedAccount() {
  try {
    const store = await loadStore();
    const accounts = Object.values(store).filter(acc => !!acc.password);
    
    if (accounts.length === 0) return null;
    
    // Sort by lastUsedAt (most recent first)
    accounts.sort((a, b) => {
      const aTime = a.lastUsedAt || a.savedAt || 0;
      const bTime = b.lastUsedAt || b.savedAt || 0;
      return bTime - aTime;
    });
    
    return accounts[0].email;
  } catch (error) {
    console.error('[CredentialsStore] Failed to get last used account:', error);
    return null;
  }
}

/**
 * Get account password data by email
 * @param {string} email
 * @returns {Promise<object|null>}
 */
export async function getAccount(email: string) {
  try {
    const store = await loadStore();
    const acc = store[email];
    if (!acc || !acc.password) return null;
    
    return {
      email: acc.email,
      password: acc.password,
      lastUsedAt: acc.lastUsedAt,
      savedAt: acc.savedAt
    };
  } catch (error) {
    console.error('[CredentialsStore] Failed to get account:', error);
    return null;
  }
}

/**
 * Save or update account password
 * @param {string} email
 * @param {string} password - Plain text password (will be encrypted)
 * @returns {Promise<boolean>}
 */
export async function savePassword(email: string, password: string) {
  try {
    const store = await loadStore();
    const masterPassword = await getEncryptionKey();
    const encryptedPassword = await encryptText(password, masterPassword);
    
    let activeProfile = 'default';
    try {
      const res = await window.xivtc.backend.call('/api/config/profiles', { method: 'GET' });
      if (res.ok && res.data) {
        const result = res.data.success ? res.data.data : res.data;
        activeProfile = result.active || 'default';
      }
    } catch (e) {
      console.error('[CredentialsStore] Failed to fetch active profile during savePassword:', e);
    }

    if (!store[email]) {
      store[email] = {
        email,
        password: encryptedPassword,
        otpSecret: null,
        autoFillOTP: false,
        savedAt: Date.now(),
        lastUsedAt: Date.now(),
        boundProfile: activeProfile
      };
    } else {
      store[email].password = encryptedPassword;
      store[email].lastUsedAt = Date.now();
      if (!store[email].boundProfile) {
        store[email].boundProfile = activeProfile;
      }
    }
    
    const success = await saveStore(store);
    if (success) {
      console.log('[CredentialsStore] Password saved:', email);
    }
    return success;
  } catch (error) {
    console.error('[CredentialsStore] Failed to save password:', error);
    return false;
  }
}

/**
 * Save or update OTP secret for account
 * @param {string} email
 * @param {string} otpSecret - Plain text OTP secret (will be encrypted)
 * @returns {Promise<boolean>}
 */
export async function saveOTPSecret(email: string, otpSecret: string) {
  try {
    const store = await loadStore();
    const masterPassword = await getEncryptionKey();
    const encryptedOTP = await encryptText(otpSecret, masterPassword);
    
    if (!store[email]) {
      store[email] = {
        email,
        password: null,
        otpSecret: encryptedOTP,
        autoFillOTP: true,
        savedAt: Date.now(),
        lastUsedAt: Date.now()
      };
    } else {
      store[email].otpSecret = encryptedOTP;
      if (store[email].autoFillOTP === undefined || store[email].autoFillOTP === null) {
        store[email].autoFillOTP = true;
      }
    }
    
    const success = await saveStore(store);
    if (success) {
      console.log('[CredentialsStore] OTP secret saved:', email);
    }
    return success;
  } catch (error) {
    console.error('[CredentialsStore] Failed to save OTP secret:', error);
    return false;
  }
}

/**
 * Delete OTP secret for a specific account
 * @param {string} email
 * @returns {Promise<boolean>}
 */
export async function deleteOTPSecret(email: string) {
  try {
    const store = await loadStore();
    if (store[email]) {
      store[email].otpSecret = null;
      
      // If record is empty of both credentials, delete it entirely
      if (!store[email].password && !store[email].otpSecret) {
        delete store[email];
      }
      
      const success = await saveStore(store);
      if (success) {
        console.log('[CredentialsStore] OTP secret deleted for:', email);
      }
      return success;
    }
    return false;
  } catch (error) {
    console.error('[CredentialsStore] Failed to delete OTP secret:', error);
    return false;
  }
}

/**
 * Delete account (both password and OTP secret)
 * @param {string} email
 * @returns {Promise<boolean>}
 */
export async function deleteAccount(email: string) {
  try {
    const store = await loadStore();
    if (store[email]) {
      delete store[email];
      const success = await saveStore(store);
      if (success) {
        console.log('[CredentialsStore] Account deleted:', email);
      }
      return success;
    }
    return false;
  } catch (error) {
    console.error('[CredentialsStore] Failed to delete account:', error);
    return false;
  }
}

/**
 * Get decrypted password
 * @param {string} email
 * @returns {Promise<string|null>}
 */
export async function getDecryptedPassword(email: string) {
  try {
    const store = await loadStore();
    const acc = store[email];
    if (!acc || !acc.password) return null;
    
    const masterPassword = await getEncryptionKey();
    return await decryptText(acc.password, masterPassword);
  } catch (error) {
    console.error('[CredentialsStore] Failed to decrypt password:', error);
    return null;
  }
}

/**
 * Get decrypted OTP secret
 * @param {string} email
 * @returns {Promise<string|null>}
 */
export async function getDecryptedOTPSecret(email: string) {
  try {
    const store = await loadStore();
    const acc = store[email];
    if (!acc || !acc.otpSecret) return null;
    
    const masterPassword = await getEncryptionKey();
    return await decryptText(acc.otpSecret, masterPassword);
  } catch (error) {
    console.error('[CredentialsStore] Failed to decrypt OTP secret:', error);
    return null;
  }
}

/**
 * Check if account has OTP secret
 * @param {string} email
 * @returns {Promise<boolean>}
 */
export async function hasOTPSecret(email: string) {
  try {
    const store = await loadStore();
    return !!(store[email] && store[email].otpSecret);
  } catch (error) {
    console.error('[CredentialsStore] Failed to check OTP secret:', error);
    return false;
  }
}

/**
 * Get auto-fill OTP setting for account
 * @param {string} email
 * @returns {Promise<boolean>}
 */
export async function getAutoFillOTP(email: string) {
  try {
    const store = await loadStore();
    return store[email]?.autoFillOTP ?? false;
  } catch (error) {
    console.error('[CredentialsStore] Failed to get autoFillOTP:', error);
    return false;
  }
}

/**
 * Save auto-fill OTP setting for account
 * @param {string} email
 * @param {boolean} autoFillOTP
 * @returns {Promise<boolean>}
 */
export async function saveAutoFillOTP(email: string, autoFillOTP: boolean) {
  try {
    const store = await loadStore();
    if (store[email]) {
      store[email].autoFillOTP = autoFillOTP;
      const success = await saveStore(store);
      if (success) {
        console.log('[CredentialsStore] AutoFillOTP saved:', email, autoFillOTP);
      }
      return success;
    }
    return false;
  } catch (error) {
    console.error('[CredentialsStore] Failed to save autoFillOTP:', error);
    return false;
  }
}

/**
 * Get profile bound to specific account
 * @param {string} email
 * @returns {Promise<string>}
 */
export async function getBoundProfile(email: string) {
  try {
    const store = await loadStore();
    return store[email]?.boundProfile || 'default';
  } catch (error) {
    console.error('[CredentialsStore] Failed to get bound profile:', error);
    return 'default';
  }
}

/**
 * Bind specific account to a profile
 * @param {string} email
 * @param {string} profileName
 * @returns {Promise<boolean>}
 */
export async function bindProfile(email: string, profileName: string) {
  try {
    const store = await loadStore();
    if (store[email]) {
      store[email].boundProfile = profileName;
      const success = await saveStore(store);
      if (success) {
        console.log(`[CredentialsStore] Bound account ${email} to profile ${profileName}`);
      }
      return success;
    }
    return false;
  } catch (error) {
    console.error('[CredentialsStore] Failed to bind profile:', error);
    return false;
  }
}

/**
 * Reset profile bindings to 'default' when a profile is deleted
 * @param {string} profileName
 * @returns {Promise<void>}
 */
export async function unbindProfile(profileName: string) {
  try {
    const store = await loadStore();
    let changed = false;
    Object.keys(store).forEach(email => {
      if (store[email].boundProfile === profileName) {
        store[email].boundProfile = 'default';
        changed = true;
      }
    });
    if (changed) {
      await saveStore(store);
      console.log(`[CredentialsStore] Unbound profile ${profileName} from all accounts`);
    }
  } catch (error) {
    console.error('[CredentialsStore] Failed to unbind profile:', error);
  }
}

/**
 * Initialize profile bindings on startup
 * @param {string} activeProfile
 * @returns {Promise<string|null>}
 */
export async function initializeAccountProfileBindings(activeProfile: string): Promise<string | null> {
  try {
    const store = await loadStore();
    const lastUsedEmail = await getLastUsedAccount();
    let changed = false;
    let targetProfileToSwitch = null;
    
    Object.keys(store).forEach(email => {
      if (store[email].password) {
        if (email === lastUsedEmail) {
          if (!store[email].boundProfile) {
            store[email].boundProfile = activeProfile;
            changed = true;
            console.log(`[CredentialsStore] Startup: Bound active account ${email} to profile ${activeProfile}`);
          } else {
            // Already has a boundProfile. Check if it matches active profile.
            // If not, we will return the target profile name to switch to it on startup.
            if (store[email].boundProfile !== activeProfile) {
              targetProfileToSwitch = store[email].boundProfile;
            }
          }
        } else {
          if (!store[email].boundProfile) {
            store[email].boundProfile = 'default';
            changed = true;
            console.log(`[CredentialsStore] Startup (compat): Bound unbound account ${email} to default profile`);
          }
        }
      }
    });
    
    if (changed) {
      await saveStore(store);
    }
    return targetProfileToSwitch;
  } catch (error) {
    console.error('[CredentialsStore] Failed to initialize profile bindings:', error);
    return null;
  }
}

/**
 * Get all saved accounts with their bound profiles
 * @returns {Promise<Array<{email: string, boundProfile: string}>>}
 */
export async function getAccountsWithProfiles() {
  try {
    const store = await loadStore();
    return Object.keys(store)
      .filter(email => !!store[email].password)
      .map(email => ({
        email,
        boundProfile: store[email].boundProfile || 'default'
      }));
  } catch (error) {
    console.error('[CredentialsStore] Failed to get accounts with profiles:', error);
    return [];
  }
}

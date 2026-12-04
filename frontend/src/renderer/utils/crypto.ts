/**
 * Encryption utilities using Web Crypto API
 * AES-256-GCM encryption for sensitive data
 */

/**
 * Derive encryption key from password/seed
 * @param {string} password - Master password or device ID
 * @param {Uint8Array} salt - Salt for key derivation
 * @returns {Promise<CryptoKey>}
 */
async function deriveKey(password: string, salt: Uint8Array<ArrayBuffer>) {
  if (typeof password !== 'string' || password.length === 0) {
    throw new Error('缺少有效的加密金鑰。');
  }
  const encoder = new TextEncoder();
  const passwordBuffer = encoder.encode(password);
  
  if (!(salt instanceof Uint8Array)) {
    throw new TypeError('Salt must be a Uint8Array');
  }
  
  // Import password as key material
  const keyMaterial = await crypto.subtle.importKey(
    'raw',
    passwordBuffer,
    { name: 'PBKDF2' },
    false,
    ['deriveBits', 'deriveKey']
  );
  
  // Derive AES key
  return crypto.subtle.deriveKey(
    {
      name: 'PBKDF2',
      salt: salt,
      iterations: 100000,
      hash: 'SHA-256'
    },
    keyMaterial,
    { name: 'AES-GCM', length: 256 },
    false,
    ['encrypt', 'decrypt']
  );
}

/**
 * Encrypt text using AES-256-GCM
 * @param {string} text - Plain text to encrypt
 * @param {string} password - Master password
 * @returns {Promise<string>} Base64 encoded encrypted data
 */
export async function encryptText(text: string, password: string) {
  try {
    const encoder = new TextEncoder();
    const data = encoder.encode(text);
    
    // Generate random IV and Salt
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const salt = crypto.getRandomValues(new Uint8Array(16));
    
    // Derive key using Uint8Array salt directly
    const key = await deriveKey(password, salt);
    
    // Encrypt
    const encrypted = await crypto.subtle.encrypt(
      { name: 'AES-GCM', iv: iv },
      key,
      data
    );
    
    // Combine salt + iv + encrypted data
    const combined = new Uint8Array(salt.length + iv.length + encrypted.byteLength);
    combined.set(salt, 0);
    combined.set(iv, salt.length);
    combined.set(new Uint8Array(encrypted), salt.length + iv.length);
    
    // Convert to base64
    return btoa(String.fromCharCode(...combined));
  } catch (error) {
    console.error('[Crypto] Encryption failed:', error);
    throw error;
  }
}

/**
 * Decrypt text using AES-256-GCM
 * @param {string} encryptedBase64 - Base64 encoded encrypted data
 * @param {string} password - Master password
 * @returns {Promise<string>} Decrypted plain text
 */
export async function decryptText(encryptedBase64: string, password: string) {
  try {
    // Decode base64
    const combined = Uint8Array.from(atob(encryptedBase64), c => c.charCodeAt(0));
    
    // Extract salt, iv, and encrypted data
    const salt = combined.slice(0, 16);
    const iv = combined.slice(16, 28);
    const encrypted = combined.slice(28);
    
    // Derive key using Uint8Array salt directly
    const key = await deriveKey(password, salt);
    
    // Decrypt
    const decrypted = await crypto.subtle.decrypt(
      { name: 'AES-GCM', iv: iv },
      key,
      encrypted
    );
    
    // Convert to string
    const decoder = new TextDecoder();
    return decoder.decode(decrypted);
  } catch (error) {
    console.error('[Crypto] Decryption failed:', error);
    throw error;
  }
}

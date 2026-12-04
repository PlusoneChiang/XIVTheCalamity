/**
 * API Error class for handling standardized error responses
 */
type ApiBody = {
    success?: boolean;
    data?: unknown;
    message?: string;
    error?: string | { code?: string; message?: string; details?: unknown };
};

type ApiResponse = { ok: boolean; status: number | null } & (
    { data?: ApiBody | null; error?: string; statusText?: string | null } | { statusText: string; json(): Promise<ApiBody> }
);

class ApiError extends Error {
    readonly code: string;
    readonly details: unknown;

    constructor(code: string, message?: string, details: unknown = null) {
        super(message);
        this.name = 'ApiError';
        this.code = code;
        this.details = details;
    }
}

/**
 * Handle API response with standardized error handling
 * @param {Object} response - xivtc response object {ok, status, data} or Fetch API response
 * @returns {Promise<T>} - Response data
 * @throws {ApiError} - Standardized API error
 */
// shortcut: 呼叫端依既有 C# 契約指定回應型別，待端點有共用驗證器後改為驗證實際資料。
async function handleApiResponse<T = unknown>(response: ApiResponse): Promise<T> {
    // Handle xivtc response format {ok, status, data}
    if (!('json' in response)) {
        if (!response.ok) {
            const errorData = response.data;
            
            // Check for standardized error format
            if (errorData?.error && typeof errorData.error === 'object' && errorData.error.code) {
                throw new ApiError(
                    errorData.error.code,
                    errorData.error.message,
                    errorData.error.details
                );
            }
            
            // Fallback for non-standardized errors
            throw new ApiError(
                'UNKNOWN_ERROR',
                (errorData && (errorData.message || (errorData.error && String(errorData.error)))) || response.error || `HTTP ${response.status}`
            );
        }
        
        // Handle standardized success response { success: true, data: {...} }
        if (response.data && response.data.success === true) {
            return response.data.data as T;
        }
        
        // Fallback for non-standardized response
        return response.data as T;
    }
    
    // Handle standard Fetch API response
    if (!response.ok) {
        let errorData;
        try {
            errorData = await response.json();
        } catch (e) {
            // Failed to parse error response
            throw new ApiError('NETWORK_ERROR', response.statusText);
        }
        
        // Check for standardized error format
        if (errorData?.error && typeof errorData.error === 'object' && errorData.error.code) {
            throw new ApiError(
                errorData.error.code,
                errorData.error.message,
                errorData.error.details
            );
        }
        
        // Fallback for non-standardized errors
        throw new ApiError(
            'UNKNOWN_ERROR',
            errorData?.message || (errorData?.error && String(errorData.error)) || response.statusText
        );
    }
    
    const data = await response.json();
    
    // Handle standardized success response { success: true, data: {...} }
    if (data?.success === true) {
        return data.data as T;
    }
    
    // Fallback for non-standardized response
    return data as T;
}

/**
 * Get error message for display
 * @param {Error} error - Error object
 * @param {object} i18n - i18n instance (optional)
 * @returns {string} - Error message
 */
function getErrorMessage(error: unknown, i18n: { t(key: string): string } | null = null) {
    if (error instanceof ApiError) {
        // Try to get i18n message if available
        if (i18n) {
            const key = `error.${error.code.toLowerCase()}`;
            const translated = i18n.t(key);
            if (translated !== key) {
                return translated;
            }
        }
        
        // Fallback to error message
        return error.message;
    }
    
    return (typeof error === 'object' && error !== null && 'message' in error
        && typeof error.message === 'string' && error.message) || 'An unknown error occurred';
}

// Export as ES6 modules
export { ApiError, handleApiResponse, getErrorMessage };

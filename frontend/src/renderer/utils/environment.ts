import { openEventStream } from './ipc.ts';
/**
 * 環境初始化工具
 */

/**
 * 初始化環境
 * @param {Function} onProgress - 進度回調函數 (progress) => void
 * @param {Function} onComplete - 完成回調函數 () => void
 * @param {Function} onError - 錯誤回調函數 (error) => void
 */
type EnvironmentProgress = {
  stage: string;
  message: string;
  isComplete: boolean;
  hasError: boolean;
};

export function initializeEnvironment(
  onProgress?: (progress: EnvironmentProgress) => void,
  onComplete?: () => void,
  onError?: (error: string) => void
) {
  const eventSource = openEventStream('/api/environment/initialize');
  
  eventSource.addEventListener('progress', (event) => {
    try {
      const data = JSON.parse(event.data);
      console.log('[Environment] Progress:', data);
      if (onProgress) {
        onProgress({
          stage: data.stage,
          message: data.message,
          isComplete: false,
          hasError: false
        });
      }
    } catch (err) {
      console.error('[Environment] Failed to parse progress:', err);
    }
  });
  
  eventSource.addEventListener('complete', (event) => {
    try {
      const data = JSON.parse(event.data);
      console.log('[Environment] Complete:', data);
      if (onProgress) {
        onProgress({
          stage: 'complete',
          message: data.message || '初始化完成',
          isComplete: true,
          hasError: false
        });
      }
      if (onComplete) {
        onComplete();
      }
      eventSource.close();
    } catch (err) {
      console.error('[Environment] Failed to parse complete:', err);
    }
  });
  
  eventSource.addEventListener('error', (event) => {
    try {
      const data = event.data ? JSON.parse(event.data) : {};
      const errorMessage = data.errorMessage || '初始化失敗';
      console.error('[Environment] Error:', errorMessage);
      if (onError) {
        onError(errorMessage);
      }
      eventSource.close();
    } catch (err) {
      console.error('[Environment] Connection error');
      if (onError) {
        onError('無法連線到後端');
      }
      eventSource.close();
    }
  });
  
  return eventSource;
}



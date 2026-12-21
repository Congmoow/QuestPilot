import { useEffect, useState, type RefObject } from 'react';
import api from '../../../api';
import { subscribeWebviewDragDrop } from '../../../platform/webviewDragDrop';
import { selectAiDropPath, selectAiImageDropPaths } from '../utils/tomlFileDrop';

export interface UseAiImportDragDropOptions {
  mode: 'ai' | 'web';
  dropZoneRef?: RefObject<HTMLElement | null>;
  loadedFileIconKey: string | null;
  onLoadImagePaths: (paths: string[]) => Promise<void>;
  onLoadAiFilePath: (filePath: string) => Promise<void>;
  onError: (title: string, message: string) => void;
}

export function useAiImportDragDrop({
  mode,
  dropZoneRef,
  loadedFileIconKey,
  onLoadImagePaths,
  onLoadAiFilePath,
  onError,
}: UseAiImportDragDropOptions) {
  const [draggingTomlFile, setDraggingTomlFile] = useState(false);
  const [draggingOverEditor, setDraggingOverEditor] = useState(false);
  const [draggingFilePaths, setDraggingFilePaths] = useState<string[]>([]);
  const [dragPosition, setDragPosition] = useState<{ x: number; y: number } | null>(null);
  const [fileIconState, setFileIconState] = useState<{ path: string; url: string } | null>(null);
  const [loadedFileIconState, setLoadedFileIconState] = useState<{
    key: string;
    url: string;
  } | null>(null);

  // 窗口失焦时兜底清理拖拽状态，杜绝浮层滞留
  useEffect(() => {
    const resetDrag = () => {
      setDraggingTomlFile(false);
      setDraggingFilePaths([]);
      setDragPosition(null);
      setDraggingOverEditor(false);
    };
    window.addEventListener('blur', resetDrag);
    return () => window.removeEventListener('blur', resetDrag);
  }, []);

  const draggingFirstPath = draggingFilePaths[0] ?? null;

  useEffect(() => {
    if (!draggingFirstPath) return;
    let cancelled = false;
    void api.icon
      .getFileIcon(draggingFirstPath)
      .then((b64) => {
        if (!cancelled) {
          setFileIconState({ path: draggingFirstPath, url: `data:image/png;base64,${b64}` });
        }
      })
      .catch(() => {
        if (!cancelled) setFileIconState(null);
      });
    return () => {
      cancelled = true;
    };
  }, [draggingFirstPath]);

  const fileIconUrl =
    draggingFirstPath && fileIconState?.path === draggingFirstPath ? fileIconState.url : null;

  useEffect(() => {
    if (!loadedFileIconKey) return;
    let cancelled = false;
    void api.icon
      .getFileIcon(loadedFileIconKey)
      .then((b64) => {
        if (!cancelled && b64) {
          setLoadedFileIconState({ key: loadedFileIconKey, url: `data:image/png;base64,${b64}` });
        }
      })
      .catch(() => {
        if (!cancelled) {
          setLoadedFileIconState((prev) => (prev?.key === loadedFileIconKey ? null : prev));
        }
      });
    return () => {
      cancelled = true;
    };
  }, [loadedFileIconKey]);

  const loadedFileIconUrl =
    loadedFileIconKey && loadedFileIconState?.key === loadedFileIconKey
      ? loadedFileIconState.url
      : null;

  useEffect(() => {
    return subscribeWebviewDragDrop(
      (event) => {
        const payload = event.payload;
        const dpr = window.devicePixelRatio || 1;
        const checkOver = (rawX: number, rawY: number) => {
          if (!dropZoneRef?.current) return true;
          const r = dropZoneRef.current.getBoundingClientRect();
          const x = rawX / dpr;
          const y = rawY / dpr;
          return x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
        };
        if (payload.type === 'enter') {
          setDraggingFilePaths(payload.paths ?? []);
          setDraggingTomlFile(true);
          setDragPosition({ x: payload.position.x / dpr, y: payload.position.y / dpr });
          setDraggingOverEditor(checkOver(payload.position.x, payload.position.y));
          return;
        }
        if (payload.type === 'over') {
          setDraggingTomlFile(true);
          setDragPosition({ x: payload.position.x / dpr, y: payload.position.y / dpr });
          setDraggingOverEditor(checkOver(payload.position.x, payload.position.y));
          return;
        }
        if (payload.type === 'leave') {
          setDraggingTomlFile(false);
          setDraggingFilePaths([]);
          setDragPosition(null);
          setDraggingOverEditor(false);
          return;
        }

        const overEditor = checkOver(payload.position.x, payload.position.y);
        setDraggingTomlFile(false);
        setDraggingFilePaths([]);
        setDragPosition(null);
        setDraggingOverEditor(false);

        if (!overEditor || mode !== 'ai') {
          return;
        }

        const imagePaths = selectAiImageDropPaths(payload.paths);
        if (imagePaths.length > 0) {
          void onLoadImagePaths(imagePaths);
          return;
        }

        const filePath = selectAiDropPath(payload.paths);
        if (!filePath) {
          onError(
            '文件格式不匹配',
            '请拖入 Word (.docx/.doc)、PDF (.pdf)、Excel (.xlsx/.xls)、.json / .toml / .md / .txt 或图片文件',
          );
          return;
        }

        void onLoadAiFilePath(filePath);
      },
      {
        onError: (err) => {
          console.warn('初始化文件拖拽监听失败:', err);
        },
      },
    );
  }, [mode, dropZoneRef, onLoadAiFilePath, onLoadImagePaths, onError]);

  return {
    draggingTomlFile,
    draggingOverEditor,
    draggingFilePaths,
    dragPosition,
    fileIconUrl,
    loadedFileIconUrl,
  };
}

export const selectTomlDropPath = (paths: string[]): string | null => {
  return paths.find((path) => path.toLowerCase().endsWith('.toml')) ?? null;
};

export const selectJsonDropPath = (paths: string[]): string | null => {
  return paths.find((path) => path.toLowerCase().endsWith('.json')) ?? null;
};

export const selectAiDropPath = (paths: string[]): string | null => {
  return paths.find((path) => /\.(md|markdown|txt)$/i.test(path)) ?? null;
};

export const isImageFileName = (name: string): boolean => /\.(png|jpe?g|webp|gif|bmp)$/i.test(name);

export const selectAiImageDropPaths = (paths: string[]): string[] => {
  return paths.filter((path) => isImageFileName(path));
};

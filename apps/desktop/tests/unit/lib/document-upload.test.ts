import { describe, expect, it } from 'vitest';
import {
  describeDocumentKind,
  isAiImportDocumentOrTextFileName,
  isBatchImportDocumentPath,
  isBatchImportSupportedPath,
  isOfficeOrPdfFileName,
} from '../../../src/lib/documentUpload';

describe('documentUpload 格式识别与工具函数', () => {
  it('正确识别 Word / PDF / Excel 及其衍生扩展名', () => {
    for (const name of [
      'paper.docx',
      'legacy.DOC',
      'exam.pdf',
      'bank.xlsx',
      'macro.xlsm',
      'old.xls',
      'binary.xlsb',
      'sheet.ods',
    ]) {
      expect(isOfficeOrPdfFileName(name)).toBe(true);
      expect(isAiImportDocumentOrTextFileName(name)).toBe(true);
      expect(isBatchImportDocumentPath(`D:\\docs\\${name}`)).toBe(true);
      expect(isBatchImportSupportedPath(`D:\\docs\\${name}`)).toBe(true);
    }

    expect(isOfficeOrPdfFileName('notes.md')).toBe(false);
    expect(isAiImportDocumentOrTextFileName('notes.md')).toBe(true);
    expect(isAiImportDocumentOrTextFileName('bank.json')).toBe(true);
    expect(isAiImportDocumentOrTextFileName('bank.toml')).toBe(true);
    expect(isBatchImportDocumentPath('D:\\docs\\bank.csv')).toBe(false);
    expect(isBatchImportSupportedPath('D:\\docs\\bank.csv')).toBe(true);
    expect(isBatchImportSupportedPath('D:\\docs\\archive.zip')).toBe(false);
  });

  it('按扩展名返回清晰的中文文档类别文案', () => {
    expect(describeDocumentKind('exam.pdf')).toBe('PDF');
    expect(describeDocumentKind('notes.docx')).toBe('Word');
    expect(describeDocumentKind('old.doc')).toBe('Word');
    expect(describeDocumentKind('sheet.xlsx')).toBe('Excel');
    expect(describeDocumentKind('sheet.xls')).toBe('Excel');
    expect(describeDocumentKind('questions.csv')).toBe('CSV');
    expect(describeDocumentKind('plain.txt')).toBe('文档');
  });
});

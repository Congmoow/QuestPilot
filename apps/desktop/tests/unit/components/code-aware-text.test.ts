import { afterEach, describe, expect, it, vi } from 'vitest';
import { isProbablyCode, parseCodeSegments } from '../../../src/lib/codeSegments';
import {
  clearMockQuestionMedia,
  extractQuestionMediaTokens,
  registerMockQuestionMedia,
  resolveQuestionMediaUrl,
  splitTextWithQuestionMedia,
} from '../../../src/lib/questionMedia';

const SAMPLE_FILE = '0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef.png';
const SAMPLE_URI = `qp-media://${SAMPLE_FILE}`;

describe('CodeAwareText', () => {
  afterEach(() => {
    clearMockQuestionMedia();
    vi.unstubAllGlobals();
    delete (globalThis as Record<string, unknown>).window;
  });

  it('不会把包含英文关键词的普通题干或选项误判为代码块', () => {
    expect(
      isProbablyCode(
        'Choose the correct statements from the following options regarding object-oriented class design and return values in Java.',
      ),
    ).toBe(false);
    expect(isProbablyCode('A class can implement multiple interfaces')).toBe(false);
    expect(isProbablyCode('A private method cannot be overridden')).toBe(false);
    expect(isProbablyCode('public 修饰符在 Java 中的作用范围是？')).toBe(false);
  });

  it('能正确识别真实代码片段与 SQL 语句', () => {
    expect(isProbablyCode('function add(a, b) {\n  return a + b;\n}')).toBe(true);
    expect(isProbablyCode('SELECT id, name FROM users WHERE active = 1')).toBe(true);
    expect(isProbablyCode('console.log(123)')).toBe(true);
  });

  it('能够拆分普通描述与 fenced 代码块混排文本', () => {
    const text = '请分析下方代码输出：\n```js\nconst a = 1;\nconsole.log(a);\n```\n结果为？';
    const segments = parseCodeSegments(text);
    expect(segments).toEqual([
      { kind: 'text', content: '请分析下方代码输出：' },
      { kind: 'code', content: 'const a = 1;\nconsole.log(a);' },
      { kind: 'text', content: '结果为？' },
    ]);
  });

  it('能够解析并按运行态路由 qp-media:// 题目配图，同时拒绝非法文件名', () => {
    const text = `如图所示：![滤波结果](${SAMPLE_URI}) 请问这是哪种滤波？`;
    const segments = splitTextWithQuestionMedia(text);
    expect(segments).toEqual([
      { kind: 'text', content: '如图所示：' },
      { kind: 'image', alt: '滤波结果', uri: SAMPLE_URI },
      { kind: 'text', content: ' 请问这是哪种滤波？' },
    ]);
    expect(extractQuestionMediaTokens(text)).toHaveLength(1);

    // 1. Tauri Windows 与 Linux/macOS 按平台解析为对应的自定义协议域名
    vi.stubGlobal('navigator', {
      userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64)',
      platform: 'Win32',
    });
    expect(resolveQuestionMediaUrl(SAMPLE_URI)).toBe(`http://qp-media.localhost/${SAMPLE_FILE}`);

    vi.stubGlobal('navigator', {
      userAgent: 'Mozilla/5.0 (X11; Linux x86_64)',
      platform: 'Linux x86_64',
    });
    expect(resolveQuestionMediaUrl(SAMPLE_URI)).toBe(`qp-media://localhost/${SAMPLE_FILE}`);

    // 2. 拒绝路径穿越与非白名单扩展名
    expect(resolveQuestionMediaUrl('qp-media://../secret.png')).toBe('');
    expect(resolveQuestionMediaUrl(`qp-media://${SAMPLE_FILE.replace('.png', '.svg')}`)).toBe('');

    // 3. dev:bridge 浏览器直连模式解析为 Vite 同源代理路径
    (globalThis as Record<string, unknown>).window = {
      __QUESTPILOT_BROWSER_DEV__: { active: true, mode: 'http-bridge' },
    };
    expect(resolveQuestionMediaUrl(SAMPLE_URI)).toBe(`/__qp_dev_bridge/media/${SAMPLE_FILE}`);

    // 4. 内存 mock 注册池优先返回 DataURL
    const fakeDataUrl = 'data:image/png;base64,AAAA';
    registerMockQuestionMedia(SAMPLE_FILE, fakeDataUrl);
    expect(resolveQuestionMediaUrl(SAMPLE_URI)).toBe(fakeDataUrl);
  });
});

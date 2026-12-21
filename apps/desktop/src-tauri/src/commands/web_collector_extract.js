(function () {
  var MAX_RAW_TEXT_CHARS = 120000;
  var MAX_IFRAME_DEPTH = 4;
  var MAX_IMAGES_PER_EXTRACT = 200;

  function cleanSpaces(text) {
    return String(text || '')
      .replace(/\u00a0/g, ' ')
      .replace(/\r\n/g, '\n')
      .replace(/\r/g, '\n')
      .replace(/[ \t]+\n/g, '\n')
      .replace(/\n{3,}/g, '\n\n')
      .trim();
  }

  function detectSite(urlStr) {
    try {
      var host = new URL(urlStr).hostname.toLowerCase();
      if (host === 'chaoxing.com' || host.endsWith('.chaoxing.com')) {
        return 'chaoxing';
      }
      if (host === 'pintia.cn' || host.endsWith('.pintia.cn')) {
        return 'pta';
      }
    } catch (_) {
      // ignore
    }
    return 'generic';
  }

  function collectAccessibleDocs(rootDoc) {
    var docs = [];
    var seen = [];
    var crossOriginFrameUrls = [];

    function visit(doc, depth) {
      if (!doc || depth > MAX_IFRAME_DEPTH || seen.indexOf(doc) >= 0) return;
      seen.push(doc);
      docs.push(doc);

      var frames = doc.querySelectorAll('iframe, frame');
      for (var i = 0; i < frames.length; i += 1) {
        var frame = frames[i];
        var rawSrc = frame.getAttribute('src') || '';
        var absSrc = '';
        if (rawSrc && rawSrc !== 'about:blank' && !rawSrc.startsWith('javascript:')) {
          try {
            absSrc = new URL(rawSrc, doc.baseURI || window.location.href).href;
          } catch (_) {
            absSrc = '';
          }
        }
        try {
          var childDoc = frame.contentDocument || (frame.contentWindow && frame.contentWindow.document);
          if (childDoc && childDoc.body) {
            visit(childDoc, depth + 1);
          } else if (absSrc && crossOriginFrameUrls.indexOf(absSrc) < 0) {
            crossOriginFrameUrls.push(absSrc);
          }
        } catch (_) {
          if (absSrc && crossOriginFrameUrls.indexOf(absSrc) < 0) {
            crossOriginFrameUrls.push(absSrc);
          }
        }
      }
    }

    visit(rootDoc, 0);
    return { docs: docs, crossOriginFrameUrls: crossOriginFrameUrls };
  }

  function isDecorativeStatusImage(img, absSrc) {
    var cls = String(img.className || '').toLowerCase();
    var alt = String(img.getAttribute('alt') || '').toLowerCase();
    var lowerSrc = String(absSrc || '').toLowerCase();
    if (
      /marking_|icon_dui|icon_cuo|ans-icon|emoticon|emoji|loading\.gif|spacer|blank\.gif/.test(
        cls + ' ' + lowerSrc + ' ' + alt,
      )
    ) {
      return true;
    }
    if (
      typeof img.naturalWidth === 'number' &&
      typeof img.naturalHeight === 'number' &&
      img.naturalWidth > 0 &&
      img.naturalHeight > 0 &&
      img.naturalWidth <= 2 &&
      img.naturalHeight <= 2
    ) {
      return true;
    }
    return false;
  }

  function createImageCollector() {
    var images = [];
    var bySrc = Object.create(null);

    function registerImage(img, doc) {
      var rawSrc =
        img.getAttribute('data-original') ||
        img.getAttribute('data-src') ||
        img.getAttribute('src') ||
        '';
      rawSrc = rawSrc.trim();
      if (!rawSrc || rawSrc.startsWith('javascript:')) return '';

      var absSrc = rawSrc;
      if (!rawSrc.startsWith('data:')) {
        try {
          absSrc = new URL(rawSrc, doc.baseURI || window.location.href).href;
        } catch (_) {
          return '';
        }
      }

      if (isDecorativeStatusImage(img, absSrc)) {
        return '';
      }

      if (bySrc[absSrc] !== undefined) {
        return '[[QP_IMG:' + bySrc[absSrc] + ']]';
      }

      if (images.length >= MAX_IMAGES_PER_EXTRACT) {
        return '[图片]';
      }

      var index = images.length;
      var alt = cleanSpaces(img.getAttribute('alt') || '').replace(/[\[\]()]/g, '');
      var inlineDataUrl = null;
      if (absSrc.startsWith('data:image/')) {
        inlineDataUrl = absSrc;
      } else {
        try {
          if (
            img.complete &&
            img.naturalWidth > 0 &&
            img.naturalHeight > 0 &&
            img.naturalWidth <= 4096 &&
            img.naturalHeight <= 4096
          ) {
            var canvas = doc.createElement('canvas');
            canvas.width = img.naturalWidth;
            canvas.height = img.naturalHeight;
            var ctx = canvas.getContext('2d');
            if (ctx) {
              ctx.drawImage(img, 0, 0);
              var dataUrl = canvas.toDataURL('image/png');
              if (dataUrl && dataUrl.startsWith('data:image/')) {
                inlineDataUrl = dataUrl;
              }
            }
          }
        } catch (_) {
          // 跨域图片画布被污染时回退至 Rust 带 Cookie/Referer 抓取
          inlineDataUrl = null;
        }
      }

      images.push({
        index: index,
        src: absSrc,
        alt: alt || '配图',
        inlineDataUrl: inlineDataUrl,
      });
      bySrc[absSrc] = index;
      return '[[QP_IMG:' + index + ']]';
    }

    return {
      images: images,
      registerImage: registerImage,
    };
  }

  function extractRichText(node, imageCollector, doc, options) {
    if (!node) return '';
    var skipSelectors = (options && options.skipSelectors) || null;
    var parts = [];

    function walk(el) {
      if (!el) return;
      if (el.nodeType === 3) {
        parts.push(el.nodeValue || '');
        return;
      }
      if (el.nodeType !== 1) return;

      var tag = el.tagName ? el.tagName.toUpperCase() : '';
      if (tag === 'SCRIPT' || tag === 'STYLE' || tag === 'NOSCRIPT' || tag === 'TEMPLATE') {
        return;
      }
      if (skipSelectors) {
        try {
          if (el.matches && el.matches(skipSelectors)) return;
        } catch (_) {
          // ignore
        }
      }
      if (tag === 'BR') {
        parts.push('\n');
        return;
      }
      if (tag === 'IMG') {
        var token = imageCollector.registerImage(el, doc);
        if (token) {
          parts.push(' ' + token + ' ');
        }
        return;
      }
      if (tag === 'SUB') {
        var subText = cleanSpaces(el.textContent || '');
        if (subText) parts.push('_' + subText);
        return;
      }
      if (tag === 'SUP') {
        var supText = cleanSpaces(el.textContent || '');
        if (supText) parts.push('^' + supText);
        return;
      }

      var isBlock =
        tag === 'P' ||
        tag === 'DIV' ||
        tag === 'LI' ||
        tag === 'TR' ||
        tag === 'H1' ||
        tag === 'H2' ||
        tag === 'H3' ||
        tag === 'H4' ||
        tag === 'H5' ||
        tag === 'H6';
      if (isBlock) parts.push('\n');
      for (var i = 0; i < el.childNodes.length; i += 1) {
        walk(el.childNodes[i]);
      }
      if (isBlock) parts.push('\n');
    }

    walk(node);
    return cleanSpaces(parts.join(''));
  }

  function mapQuestionType(rawTypeText, optionCount, stemText) {
    var t = String(rawTypeText || '');
    if (/多选/.test(t)) return 'multiple';
    if (/单选/.test(t)) return 'single';
    if (/判断/.test(t)) return 'boolean';
    if (/填空/.test(t)) return 'fill';
    if (/简答|问答|论述|计算|名词解释|分析|编程|综合|主观/.test(t)) return 'short';
    if (optionCount >= 2) return 'single';
    if (/(?:_{2,}|（\s*）|\(\s*\))/.test(stemText || '')) return 'fill';
    return 'short';
  }

  function stripStemHeader(stem) {
    var out = cleanSpaces(stem);
    // 去掉题号前缀，例如 `1.`、`1、`、`12．`
    out = out.replace(/^\d+\s*[\.、．:：)]\s*/, '');
    // 去掉紧跟的题型与分值前缀，例如 `(单选题, 2.0分)`、`【多选题】`、`[判断题]`
    out = out.replace(
      /^(?:[\(（\[【]\s*(?:单选|多选|判断|填空|简答|问答|论述|计算|名词解释|分析|编程|综合|主观)题?[^\)）\]】]{0,20}[\)）\]】]\s*)+/,
      '',
    );
    // 再清一次可能残余的题号
    out = out.replace(/^\d+\s*[\.、．:：)]\s*/, '');
    return cleanSpaces(out);
  }

  function normalizeFillSlots(raw) {
    var text = cleanSpaces(raw);
    if (!text) return '';
    // 匹配学习通 `(1) xxx (2) yyy` 或 `第1空：xxx 第2空：yyy`
    var slotMatches = [];
    var numberedRe = /(?:^|\n|\s)(?:[\(（]\s*\d+\s*[\)）]|第\s*\d+\s*空\s*[:：]?)\s*([^\n]+)/g;
    var m;
    while ((m = numberedRe.exec(text)) !== null) {
      var val = cleanSpaces(m[1]).replace(/^[;；,，\s]+|[;；,，\s]+$/g, '');
      if (val) slotMatches.push(val);
    }
    if (slotMatches.length >= 2) {
      return slotMatches.join('|');
    }
    if (slotMatches.length === 1) {
      return slotMatches[0];
    }
    return text.replace(/\n+/g, '|');
  }

  function normalizeBooleanText(raw) {
    var t = cleanSpaces(raw).toLowerCase();
    if (/^(?:正确|对|是|√|true|right|t)$/.test(t)) return '正确';
    if (/^(?:错误|错|否|×|false|wrong|f)$/.test(t)) return '错误';
    return cleanSpaces(raw);
  }

  function normalizeExtractedAnswer(qType, rawAnswer) {
    var raw = cleanSpaces(rawAnswer);
    if (!raw) return '';
    if (qType === 'boolean') return normalizeBooleanText(raw);
    if (qType === 'fill') return normalizeFillSlots(raw);
    if (qType === 'single' || qType === 'multiple') {
      var letters = raw.toUpperCase().match(/[A-H]/g);
      if (letters && letters.length > 0) {
        var uniq = [];
        for (var i = 0; i < letters.length; i += 1) {
          if (uniq.indexOf(letters[i]) < 0) uniq.push(letters[i]);
        }
        return qType === 'multiple' ? uniq.join('|') : uniq[0];
      }
    }
    return raw;
  }

  function parseOptionElement(li, idx, imageCollector, doc) {
    var raw = extractRichText(li, imageCollector, doc);
    if (!raw) return null;
    var letterMatch = raw.match(/^([A-H])(?:\s*[\.、．:：)]\s*|\s+)([\s\S]+)$/);
    if (letterMatch) {
      return {
        id: letterMatch[1].toUpperCase(),
        text: cleanSpaces(letterMatch[2]),
      };
    }
    var fallbackId = String.fromCharCode(65 + idx);
    return {
      id: fallbackId,
      text: raw,
    };
  }

  function isMarkedCorrect(container) {
    if (!container) return false;
    if (
      container.querySelector(
        '.marking_dui, .icon_dui, .fr.dui, .dui, .right_icon, [class*="marking_dui"]',
      )
    ) {
      return true;
    }
    if (
      container.querySelector(
        '.marking_cuo, .marking_bandui, .icon_cuo, .fr.cuo, .cuo, [class*="marking_cuo"]',
      )
    ) {
      return false;
    }
    return false;
  }

  function extractAnswerAndAnalysisFromBlock(answerRoot, container, qType, imageCollector, doc) {
    var rightAnswer = '';
    var myAnswer = '';
    var analysis = '';

    if (answerRoot) {
      // 1. 优先精准抓取学习通新版 `.colorGreen` / `.rightAnswerContent` 与 `.analysis`
      var rightEl = answerRoot.querySelector(
        '.rightAnswerContent, .mark_key .colorGreen, .colorGreen .answerCon, .colorGreen',
      );
      if (rightEl) {
        rightAnswer = extractRichText(rightEl, imageCollector, doc);
        rightAnswer = rightAnswer.replace(/^(?:正确|参考)?答案\s*[:：]?\s*/, '');
      }

      var myEl = answerRoot.querySelector(
        '.myAnswerContent, .mark_key .colorDeep, .colorDeep .answerCon, .colorDeep',
      );
      if (myEl) {
        myAnswer = extractRichText(myEl, imageCollector, doc);
        myAnswer = myAnswer.replace(/^(?:我的|学生)答案\s*[:：]?\s*/, '');
      }

      var anaEl =
        answerRoot.querySelector('.analysis, .mark_analysis, .Py_tk') ||
        (container ? container.querySelector('.analysis, .mark_analysis, .Py_tk') : null);
      if (anaEl) {
        analysis = extractRichText(anaEl, imageCollector, doc);
        analysis = analysis.replace(/^(?:答案)?解析\s*[:：]?\s*/, '');
      }

      // 2. 文本行兜底匹配「正确答案：」「参考答案：」「答案解析：」
      var fullText = extractRichText(answerRoot, imageCollector, doc);
      if (!rightAnswer) {
        var rightMatch = fullText.match(
          /(?:正确|参考|标准)答案\s*[:：]\s*([\s\S]*?)(?=(?:我的答案|学生答案|答案解析|解析\s*[:：]|得分|批语|$))/,
        );
        if (rightMatch) {
          rightAnswer = cleanSpaces(rightMatch[1]);
        }
      }
      if (!myAnswer) {
        var myMatch = fullText.match(
          /(?:我的|学生)答案\s*[:：]\s*([\s\S]*?)(?=(?:正确答案|参考答案|标准答案|答案解析|解析\s*[:：]|得分|批语|$))/,
        );
        if (myMatch) {
          myAnswer = cleanSpaces(myMatch[1]);
        }
      }
      if (!analysis) {
        var anaMatch = fullText.match(
          /(?:答案)?解析\s*[:：]\s*([\s\S]*?)(?=(?:得分|批语|$))/,
        );
        if (anaMatch) {
          analysis = cleanSpaces(anaMatch[1]);
        }
      }
    }

    var finalAnswer = normalizeExtractedAnswer(qType, rightAnswer);
    var answerUncertain = false;

    if (!finalAnswer) {
      if (myAnswer && isMarkedCorrect(container)) {
        finalAnswer = normalizeExtractedAnswer(qType, myAnswer);
      } else {
        finalAnswer = '';
        answerUncertain = true;
      }
    }

    return {
      answer: finalAnswer,
      analysis: cleanSpaces(analysis),
      answerUncertain: answerUncertain,
    };
  }

  function extractChaoxingV2(docs, imageCollector) {
    var questions = [];
    for (var d = 0; d < docs.length; d += 1) {
      var doc = docs[d];
      var nodes = doc.querySelectorAll('.questionLi, .examPaper_subject');
      for (var i = 0; i < nodes.length; i += 1) {
        var el = nodes[i];
        var stemEl = el.querySelector('.mark_name, .qtContent, .stem_content, h3.mark_name');
        if (!stemEl) continue;

        var typeHintEl = el.querySelector('.colorShallow, .type_tit, .qtType');
        var typeHintText = typeHintEl ? typeHintEl.textContent || '' : '';
        var rawStemWithHeader = extractRichText(stemEl, imageCollector, doc);
        var content = stripStemHeader(rawStemWithHeader);
        if (!content) continue;

        var options = [];
        var optNodes = el.querySelectorAll('.mark_letter li, .stem_answer .answer_p, ul.mark_letter > li');
        for (var j = 0; j < optNodes.length; j += 1) {
          var parsedOpt = parseOptionElement(optNodes[j], options.length, imageCollector, doc);
          if (parsedOpt && parsedOpt.text) {
            options.push(parsedOpt);
          }
        }

        var qType = mapQuestionType(typeHintText || rawStemWithHeader, options.length, content);
        if (qType !== 'single' && qType !== 'multiple') {
          options = [];
        }

        var answerRoot = el.querySelector('.mark_answer, .mark_key, .answerBg');
        var ansInfo = extractAnswerAndAnalysisFromBlock(
          answerRoot,
          el,
          qType,
          imageCollector,
          doc,
        );

        var imgMatches = (
          content +
          ' ' +
          options.map(function (o) {
            return o.text;
          }).join(' ') +
          ' ' +
          ansInfo.analysis
        ).match(/\[\[QP_IMG:\d+\]\]/g);

        questions.push({
          type: qType,
          content: content,
          options: options,
          answer: ansInfo.answer,
          analysis: ansInfo.analysis,
          answerUncertain: ansInfo.answerUncertain,
          imageCount: imgMatches ? imgMatches.length : 0,
        });
      }
    }
    return questions;
  }

  function extractChaoxingV1(docs, imageCollector) {
    var questions = [];
    for (var d = 0; d < docs.length; d += 1) {
      var doc = docs[d];
      var nodes = doc.querySelectorAll('.TiMu');
      for (var i = 0; i < nodes.length; i += 1) {
        var el = nodes[i];
        var titleEl = el.querySelector('.Zy_TItle .clearfix, .Zy_TItle');
        if (!titleEl) continue;

        var rawStemWithHeader = extractRichText(titleEl, imageCollector, doc);
        var content = stripStemHeader(rawStemWithHeader);
        if (!content) continue;

        var options = [];
        var optNodes = el.querySelectorAll('.Zy_ulTop li');
        for (var j = 0; j < optNodes.length; j += 1) {
          var parsedOpt = parseOptionElement(optNodes[j], options.length, imageCollector, doc);
          if (parsedOpt && parsedOpt.text) {
            options.push(parsedOpt);
          }
        }

        var qType = mapQuestionType(rawStemWithHeader, options.length, content);
        if (qType !== 'single' && qType !== 'multiple') {
          options = [];
        }

        var answerRoot = el.querySelector('.Py_answer, .Zy_ulTk');
        var ansInfo = extractAnswerAndAnalysisFromBlock(
          answerRoot,
          el,
          qType,
          imageCollector,
          doc,
        );

        var imgMatches = (
          content +
          ' ' +
          options.map(function (o) {
            return o.text;
          }).join(' ') +
          ' ' +
          ansInfo.analysis
        ).match(/\[\[QP_IMG:\d+\]\]/g);

        questions.push({
          type: qType,
          content: content,
          options: options,
          answer: ansInfo.answer,
          analysis: ansInfo.analysis,
          answerUncertain: ansInfo.answerUncertain,
          imageCount: imgMatches ? imgMatches.length : 0,
        });
      }
    }
    return questions;
  }

  function detectFontObfuscation(docs) {
    for (var d = 0; d < docs.length; d += 1) {
      var doc = docs[d];
      if (doc.querySelector('.font-cxsecret, [class*="cxsecret"]')) {
        return true;
      }
      var styles = doc.querySelectorAll('style');
      for (var i = 0; i < styles.length; i += 1) {
        if (/font-cxsecret/i.test(styles[i].textContent || '')) {
          return true;
        }
      }
    }
    return false;
  }

  function extractRawPageText(docs, imageCollector) {
    var chunks = [];
    for (var d = 0; d < docs.length; d += 1) {
      var doc = docs[d];
      var root =
        doc.querySelector('.mark_table, .ZyBottom, main, article, #mainContent') || doc.body;
      if (!root) continue;
      var text = extractRichText(root, imageCollector, doc, {
        skipSelectors: 'nav, header, footer, aside, .sidebar, .nav, .footer',
      });
      if (text) chunks.push(text);
    }
    var joined = cleanSpaces(chunks.join('\n\n'));
    if (joined.length > MAX_RAW_TEXT_CHARS) {
      return joined.slice(0, MAX_RAW_TEXT_CHARS);
    }
    return joined;
  }

  try {
    var pageUrl = String(window.location.href || '');
    var pageTitle = cleanSpaces(document.title || '');
    var detectedSite = detectSite(pageUrl);
    var collected = collectAccessibleDocs(document);
    var docs = collected.docs;
    var imageCollector = createImageCollector();

    var hasFontObfuscation = detectFontObfuscation(docs);
    var warnings = [];
    if (hasFontObfuscation) {
      warnings.push(
        '检测到当前页面启用了学习通加密字体（font-cxsecret），直接提取的文字可能存在乱码，请仔细核对或改用截图 OCR 导入。',
      );
    }

    var questions = [];
    var strategy = 'generic_text';

    var v2Questions = extractChaoxingV2(docs, imageCollector);
    if (v2Questions.length > 0) {
      questions = v2Questions;
      strategy = 'chaoxing_v2';
    } else {
      var v1Questions = extractChaoxingV1(docs, imageCollector);
      if (v1Questions.length > 0) {
        questions = v1Questions;
        strategy = 'chaoxing_v1';
      }
    }

    var rawPageText = extractRawPageText(docs, imageCollector);

    var uncertainCount = 0;
    for (var k = 0; k < questions.length; k += 1) {
      if (questions[k].answerUncertain) uncertainCount += 1;
    }
    if (uncertainCount > 0) {
      warnings.push(
        '有 ' +
          uncertainCount +
          ' 道题未在页面中找到明确标准答案（已自动留空以防混入错答），请在右侧预览区核对补充。',
      );
    }

    return {
      ok: true,
      url: pageUrl,
      title: pageTitle,
      detectedSite: detectedSite,
      strategy: strategy,
      questions: questions,
      rawPageText: rawPageText,
      images: imageCollector.images,
      warnings: warnings,
      hasFontObfuscation: hasFontObfuscation,
      crossOriginFrameUrls: collected.crossOriginFrameUrls,
    };
  } catch (err) {
    return {
      ok: false,
      error: String(err && err.message ? err.message : err),
    };
  }
})()

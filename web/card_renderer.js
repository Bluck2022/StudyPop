// StudyPop v3.0 Shared Rich Card Renderer (Phase 1 + Phase 2 Complete)
// Powers BOTH StudyPopVocab.exe (study.html) and StudyPop.exe timed adaptive popup (popup.html)
// Zero external CDN dependencies: built-in offline LaTeX Math renderer, multi-language Code syntax highlighter,
// Unified Front/Back Image Card (Mandala-ready), Image Occlusion, Cloze, MCQ, Multi-MCQ, Ordering, Matching, Audio, Video, Scenario.

(function (global) {
  'use strict';

  function escHtml(s) {
    return String(s || '').replace(/[&<>"']/g, c => ({
      '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;'
    }[c]));
  }

  function mediaUrl(name) {
    if (!name) return '';
    if (/^(data:|https?:|\/media\/)/i.test(name)) return name;
    return '/media/' + encodeURIComponent(name);
  }

  const IMG_ICON_SVG = '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="vertical-align:-2px;margin-right:4px;flex-shrink:0;"><rect x="3" y="3" width="18" height="18" rx="3"/><circle cx="8.5" cy="8.5" r="1.5"/><path d="m21 15-5-5L5 21"/></svg>';

  let CUR_LANG = 'en';

  const CR_I18N = {
    zh: {
      defDeck: '默认卡片组',
      k_word: '单词', k_sentence: '句子', k_basic: '问答题', k_reverse: '⇄ 双向记忆',
      k_cloze: '⬜ 挖空题', k_image_card: '图片卡片', k_image_occlusion: '🧩 图片遮挡',
      k_typing: '⌨️ 输入答案', k_true_false: '✓✗ 判断题', k_error_book: '📕 错题本',
      k_mcq: '🔘 单选题', k_multi_mcq: '☑ 多选题', k_math: '∑ 数学公式',
      k_audio: '🎧 听力题', k_video: '🎬 视频学习', k_ordering: '🔢 排序题',
      k_matching: '🔗 连线匹配', k_code: '💻 编程题', k_scenario: '🎭 情景应用',
      zoom: '全屏放大', copy: '📋 复制', copied: '✓ 已复制',
      noImg: '尚未上传图片', frontImg: '正面图片', backImg: '背面图片', glanceUnit: 's 闪视',
      cmpFront: '🔄 对照正面原图', toBackImg: '切回背面图片',
      flipImgHint: '点击图片或按 Space 翻面', flipHint: '点击卡片或按 Space 翻面',
      occHint: '点击任意遮挡块单独偷看 · 按 Space 全部揭晓',
      submitMulti: '✓ 提交多选判定', exactRight: '🎉 回答完全正确！', wrongAns: '❌ 回答有误 · ',
      stdAns: '正确答案：', mathHint: '独立推导计算后，点击卡片或按 Space 核对公式解答',
      audioTitle: '🎧 专注听音，回忆原文与含义', playTts: '🔊 播放自然语音朗读 (R)',
      audioFallback: '未上传录音文件时自动使用 Edge 神经语音朗读原文',
      audioHint: '听完后按 Space 显示听力原文与译文',
      noVideo: '尚未上传视频文件（支持 MP4 / WebM）', loop: '🔁 循环',
      videoHint: '观察视频内容后按 Space 查看要点与解析',
      orderPrompt: '请按正确顺序排列以下条目', checkOrder: '✓ 检查顺序',
      orderOk: '🎉 排序完全正确！', orderErr: '❌ 顺序有偏差，正确顺序如下：', shouldBe: '应排 #',
      matchPrompt: '点击左侧条目，再点击右侧对应释义完成配对', matchProg: '已完成', matchUnit: '组 · 按 Space 揭晓全部',
      matchAll: '🎉 全部配对已揭晓！',
      codeQ: '题目代码', codeA: '参考答案', codeInpPh: '可在此试写补全代码或输出结果（Enter 核对）…',
      codeHint: '思考运行结果或补全代码 · 按 Space 查看参考答案',
      scenCtx: '🎬 场景设定：', scenHint: '先模拟你的应对方案 · 按 Space 查看推荐思路',
      scenAns: '✅ 推荐思路 / 参考解答：',
      clozeHint: '按 Space 揭晓填空 #',
      tfTrue: '✓ 正确', tfFalse: '✗ 错误', tfRight: '🎉 回答正确！', tfTrueFull: '✓ 正确 (True)', tfFalseFull: '✗ 错误 (False)',
      typePrompt: '请输入答案', typePh: '输入答案后按 Enter 核对…',
      errHint: '先独立思考解题思路 · 按 Space 查看错因与正解', errReason: '⚠️ 曾犯错因：'
    },
    en: {
      defDeck: 'Default Deck',
      k_word: 'Word', k_sentence: 'Sentence', k_basic: 'Basic Q&A', k_reverse: '⇄ Reverse',
      k_cloze: '⬜ Cloze', k_image_card: 'Image Card', k_image_occlusion: '🧩 Occlusion',
      k_typing: '⌨️ Type Answer', k_true_false: '✓✗ True / False', k_error_book: '📕 Error Log',
      k_mcq: '🔘 Single Choice', k_multi_mcq: '☑ Multi Choice', k_math: '∑ Math Formula',
      k_audio: '🎧 Listening', k_video: '🎬 Video Study', k_ordering: '🔢 Ordering',
      k_matching: '🔗 Matching', k_code: '💻 Coding', k_scenario: '🎭 Scenario',
      zoom: 'Zoom fullscreen', copy: '📋 Copy', copied: '✓ Copied',
      noImg: 'No image uploaded yet', frontImg: 'Front Image', backImg: 'Back Image', glanceUnit: 's glance',
      cmpFront: '🔄 Compare Front', toBackImg: 'Back Image',
      flipImgHint: 'Click image or press Space to flip', flipHint: 'Click card or press Space to flip',
      occHint: 'Click any box to peek · Press Space to reveal all',
      submitMulti: '✓ Submit Selection', exactRight: '🎉 Correct!', wrongAns: '❌ Incorrect · ',
      stdAns: 'Answer: ', mathHint: 'Work out the solution, then press Space to verify',
      audioTitle: '🎧 Listen carefully and recall the text', playTts: '🔊 Play Natural Voice (R)',
      audioFallback: 'Uses Edge Neural TTS automatically when no audio file is attached',
      audioHint: 'Press Space to reveal transcript and translation',
      noVideo: 'No video uploaded yet (MP4 / WebM)', loop: '🔁 Loop',
      videoHint: 'Watch carefully, then press Space to view key points',
      orderPrompt: 'Arrange the items in the correct order', checkOrder: '✓ Check Order',
      orderOk: '🎉 Perfect order!', orderErr: '❌ Not quite — correct order:', shouldBe: 'Should be #',
      matchPrompt: 'Click an item on the left, then its match on the right', matchProg: 'Matched', matchUnit: '· Press Space to reveal all',
      matchAll: '🎉 All pairs revealed!',
      codeQ: 'Question Code', codeA: 'Reference Solution', codeInpPh: 'Type code completion or output (Enter to check)…',
      codeHint: 'Think through the output or fix · Press Space for reference',
      scenCtx: '🎬 Scenario:', scenHint: 'Formulate your response · Press Space for guidance',
      scenAns: '✅ Recommended Approach:',
      clozeHint: 'Press Space to reveal blank #',
      tfTrue: '✓ True', tfFalse: '✗ False', tfRight: '🎉 Correct!', tfTrueFull: '✓ True', tfFalseFull: '✗ False',
      typePrompt: 'Type your answer', typePh: 'Type answer and press Enter…',
      errHint: 'Solve independently first · Press Space for mistake & solution', errReason: '⚠️ Previous Mistake:'
    },
    fi: {
      defDeck: 'Oletuspakka',
      k_word: 'Sana', k_sentence: 'Lause', k_basic: 'Kysymys', k_reverse: '⇄ Kaksisuuntainen',
      k_cloze: '⬜ Aukkotehtävä', k_image_card: 'Kuvakortti', k_image_occlusion: '🧩 Kuvapeitto',
      k_typing: '⌨️ Kirjoitus', k_true_false: '✓✗ Tosi / Epätosi', k_error_book: '📕 Virhekortti',
      k_mcq: '🔘 Monivalinta', k_multi_mcq: '☑ Usea valinta', k_math: '∑ Matematiikka',
      k_audio: '🎧 Kuuntelu', k_video: '🎬 Video', k_ordering: '🔢 Järjestys',
      k_matching: '🔗 Yhdistä', k_code: '💻 Koodaus', k_scenario: '🎭 Tilanne',
      zoom: 'Suurenna', copy: '📋 Kopioi', copied: '✓ Kopioitu',
      frontImg: 'Etukuva', backImg: 'Takakuva', cmpFront: '🔄 Vertaa etukuvaan', toBackImg: 'Takakuva',
      flipImgHint: 'Klikkaa tai paina Space kääntääksesi', flipHint: 'Klikkaa tai paina Space kääntääksesi',
      submitMulti: '✓ Tarkista', checkOrder: '✓ Tarkista järjestys', tfTrue: '✓ Tosi', tfFalse: '✗ Epätosi'
    },
    sv: {
      defDeck: 'Standardlek',
      k_word: 'Ord', k_sentence: 'Mening', k_basic: 'Fråga & Svar', k_reverse: '⇄ Omvänd',
      k_cloze: '⬜ Lucktext', k_image_card: 'Bildkort', k_image_occlusion: '🧩 Bildtäckning',
      k_typing: '⌨️ Skriv svar', k_true_false: '✓✗ Sant / Falskt', k_error_book: '📕 Felbok',
      k_mcq: '🔘 Enkelval', k_multi_mcq: '☑ Flerval', k_math: '∑ Matematik',
      k_audio: '🎧 Lyssna', k_video: '🎬 Video', k_ordering: '🔢 Ordning',
      k_matching: '🔗 Para ihop', k_code: '💻 Kodning', k_scenario: '🎭 Scenario',
      zoom: 'Förstora', copy: '📋 Kopiera', copied: '✓ Kopierad',
      frontImg: 'Framsida', backImg: 'Baksida', cmpFront: '🔄 Jämför framsida', toBackImg: 'Baksida',
      flipImgHint: 'Klicka eller tryck Space för att vända', flipHint: 'Klicka eller tryck Space för att vända',
      submitMulti: '✓ Kontrollera', checkOrder: '✓ Kontrollera ordning', tfTrue: '✓ Sant', tfFalse: '✗ Falskt'
    },
    de: {
      defDeck: 'Standardstapel',
      k_word: 'Wort', k_sentence: 'Satz', k_basic: 'Frage & Antwort', k_reverse: '⇄ Beidseitig',
      k_cloze: '⬜ Lückentext', k_image_card: 'Bildkarte', k_image_occlusion: '🧩 Bildabdeckung',
      k_typing: '⌨️ Eingabe', k_true_false: '✓✗ Richtig / Falsch', k_error_book: '📕 Fehlerbuch',
      k_mcq: '🔘 Einzelwahl', k_multi_mcq: '☑ Mehrfachwahl', k_math: '∑ Mathematik',
      k_audio: '🎧 Hörverstehen', k_video: '🎬 Video', k_ordering: '🔢 Sortieren',
      k_matching: '🔗 Zuordnen', k_code: '💻 Programmieren', k_scenario: '🎭 Szenario',
      zoom: 'Vergrößern', copy: '📋 Kopieren', copied: '✓ Kopiert',
      frontImg: 'Vorderseite', backImg: 'Rückseite', cmpFront: '🔄 Vorderseite zeigen', toBackImg: 'Rückseite',
      flipImgHint: 'Klicken oder Leertaste zum Drehen', flipHint: 'Klicken oder Leertaste zum Drehen',
      submitMulti: '✓ Prüfen', checkOrder: '✓ Reihenfolge prüfen', tfTrue: '✓ Richtig', tfFalse: '✗ Falsch'
    },
    fr: {
      defDeck: 'Paquet par défaut',
      k_word: 'Mot', k_sentence: 'Phrase', k_basic: 'Question / Réponse', k_reverse: '⇄ Inversée',
      k_cloze: '⬜ Texte à trous', k_image_card: 'Carte image', k_image_occlusion: '🧩 Occlusion',
      k_typing: '⌨️ Saisie', k_true_false: '✓✗ Vrai / Faux', k_error_book: '📕 Erreurs',
      k_mcq: '🔘 Choix unique', k_multi_mcq: '☑ Choix multiple', k_math: '∑ Maths',
      k_audio: '🎧 Audio', k_video: '🎬 Vidéo', k_ordering: '🔢 Ordre',
      k_matching: '🔗 Associer', k_code: '💻 Code', k_scenario: '🎭 Scénario',
      zoom: 'Agrandir', copy: '📋 Copier', copied: '✓ Copié',
      frontImg: 'Recto', backImg: 'Verso', cmpFront: '🔄 Voir le recto', toBackImg: 'Verso',
      flipImgHint: 'Cliquez ou appuyez sur Espace', flipHint: 'Cliquez ou appuyez sur Espace',
      submitMulti: '✓ Valider', checkOrder: '✓ Vérifier', tfTrue: '✓ Vrai', tfFalse: '✗ Faux'
    },
    es: {
      defDeck: 'Mazo por defecto',
      k_word: 'Palabra', k_sentence: 'Frase', k_basic: 'Pregunta / Resp.', k_reverse: '⇄ Bidireccional',
      k_cloze: '⬜ Huecos', k_image_card: 'Tarjeta imagen', k_image_occlusion: '🧩 Oclusión',
      k_typing: '⌨️ Escribir', k_true_false: '✓✗ Verdadero / Falso', k_error_book: '📕 Errores',
      k_mcq: '🔘 Opción única', k_multi_mcq: '☑ Opción múltiple', k_math: '∑ Matemáticas',
      k_audio: '🎧 Audio', k_video: '🎬 Vídeo', k_ordering: '🔢 Ordenar',
      k_matching: '🔗 Emparejar', k_code: '💻 Código', k_scenario: '🎭 Escenario',
      zoom: 'Ampliar', copy: '📋 Copiar', copied: '✓ Copiado',
      frontImg: 'Anverso', backImg: 'Reverso', cmpFront: '🔄 Ver anverso', toBackImg: 'Reverso',
      flipImgHint: 'Haz clic o pulsa Espacio para girar', flipHint: 'Haz clic o pulsa Espacio para girar',
      submitMulti: '✓ Comprobar', checkOrder: '✓ Comprobar orden', tfTrue: '✓ Verdadero', tfFalse: '✗ Falso'
    },
    ja: {
      defDeck: 'デフォルトデッキ',
      k_word: '単語', k_sentence: '例文', k_basic: '一問一答', k_reverse: '⇄ 双方向',
      k_cloze: '⬜ 穴埋め', k_image_card: '画像カード', k_image_occlusion: '🧩 画像隠し',
      k_typing: '⌨️ 入力解答', k_true_false: '✓✗ ○×問題', k_error_book: '📕 間違いノート',
      k_mcq: '🔘 単一選択', k_multi_mcq: '☑ 複数選択', k_math: '∑ 数学公式',
      k_audio: '🎧 リスニング', k_video: '🎬 動画学習', k_ordering: '🔢 並べ替え',
      k_matching: '🔗 マッチング', k_code: '💻 プログラミング', k_scenario: '🎭 シナリオ',
      zoom: '拡大表示', copy: '📋 コピー', copied: '✓ コピー済',
      frontImg: '表面画像', backImg: '裏面画像', cmpFront: '🔄 表面と比較', toBackImg: '裏面画像',
      flipImgHint: 'クリックまたは Space で反転', flipHint: 'クリックまたは Space で反転',
      submitMulti: '✓ 判定する', checkOrder: '✓ 順番を確認', tfTrue: '✓ 正しい', tfFalse: '✗ 誤り'
    }
  };

  function setLang(lang) {
    CUR_LANG = CR_I18N[lang] ? lang : 'en';
  }

  function ct(key) {
    const d = CR_I18N[CUR_LANG] || CR_I18N.en;
    return d[key] ?? CR_I18N.en[key] ?? key;
  }

  function displayDeck(name) {
    const s = String(name || '默认卡片组');
    if (s === '默认卡片组') return ct('defDeck');
    return s.replace(/^默认卡片组::/, ct('defDeck') + '::');
  }

  const KIND_CLS = {
    word: '', sentence: 'sent', basic: '', reverse: 'sent', cloze: 'sent',
    image_card: 'mandala', mandala: 'mandala', image_occlusion: 'mandala',
    typing: 'sent', true_false: '', error_book: 'err', mcq: 'sent', multi_mcq: 'sent',
    math: 'mandala', audio: '', video: 'mandala', ordering: 'sent', matching: 'sent',
    code: 'code', scenario: ''
  };

  function getKindMeta(kind) {
    const k = kind === 'mandala' ? 'image_card' : (kind || 'word');
    const label = ct('k_' + k);
    const cls = KIND_CLS[k] || '';
    if (k === 'image_card') {
      return { label, html: IMG_ICON_SVG + escHtml(label), cls };
    }
    return { label, cls };
  }

  // -------------------------------------------------------------------------
  // Built-in Offline LaTeX Math Renderer (supports $...$ and $$...$$)
  // -------------------------------------------------------------------------
  const MATH_SYMS = {
    alpha: 'α', beta: 'β', gamma: 'γ', delta: 'δ', epsilon: 'ε', varepsilon: 'ε',
    zeta: 'ζ', eta: 'η', theta: 'θ', vartheta: 'ϑ', iota: 'ι', kappa: 'κ',
    lambda: 'λ', mu: 'μ', nu: 'ν', xi: 'ξ', pi: 'π', rho: 'ρ', sigma: 'σ',
    tau: 'τ', upsilon: 'υ', phi: 'φ', varphi: 'φ', chi: 'χ', psi: 'ψ', omega: 'ω',
    Gamma: 'Γ', Delta: 'Δ', Theta: 'Θ', Lambda: 'Λ', Xi: 'Ξ', Pi: 'Π',
    Sigma: 'Σ', Phi: 'Φ', Psi: 'Ψ', Omega: 'Ω',
    infty: '∞', pm: '±', mp: '∓', times: '×', div: '÷', cdot: '·', ast: '∗',
    le: '≤', leq: '≤', ge: '≥', geq: '≥', ne: '≠', neq: '≠', approx: '≈',
    equiv: '≡', sim: '∼', propto: '∝', to: '→', rightarrow: '→', leftarrow: '←',
    Rightarrow: '⇒', Leftarrow: '⇐', leftrightarrow: '↔', Leftrightarrow: '⇔',
    in: '∈', notin: '∉', subset: '⊂', subseteq: '⊆', supset: '⊃', cup: '∪', cap: '∩',
    emptyset: '∅', forall: '∀', exists: '∃', neg: '¬', land: '∧', lor: '∨',
    partial: '∂', nabla: '∇', sum: '∑', prod: '∏', int: '∫', iint: '∬', oint: '∮',
    lim: 'lim', sin: 'sin', cos: 'cos', tan: 'tan', cot: 'cot', sec: 'sec', csc: 'csc',
    log: 'log', ln: 'ln', exp: 'exp', max: 'max', min: 'min', deg: '°', circ: '∘',
    angle: '∠', perp: '⊥', parallel: '∥', triangle: '△', therefore: '∴', because: '∵',
    cdots: '⋯', ldots: '…', dots: '…', quad: ' ', qquad: '  ', ',': ' ', ';': ' '
  };

  function readGroup(src, pos) {
    while (pos < src.length && src[pos] === ' ') pos++;
    if (pos >= src.length) return { content: '', next: pos };
    if (src[pos] === '{') {
      let depth = 0;
      let start = pos + 1;
      for (let i = pos; i < src.length; i++) {
        if (src[i] === '{') depth++;
        else if (src[i] === '}') {
          depth--;
          if (depth === 0) return { content: src.slice(start, i), next: i + 1 };
        }
      }
      return { content: src.slice(start), next: src.length };
    }
    if (src[pos] === '\\') {
      let j = pos + 1;
      while (j < src.length && /[A-Za-z]/.test(src[j])) j++;
      if (j === pos + 1 && j < src.length) j++;
      return { content: src.slice(pos, j), next: j };
    }
    return { content: src[pos], next: pos + 1 };
  }

  function renderLatexExpr(raw) {
    const src = String(raw || '').trim();
    // Handle matrices \begin{pmatrix}...\end{pmatrix} or bmatrix / vmatrix
    const matRe = /\\begin\{(p|b|v|)matrix\}([\s\S]*?)\\end\{\1matrix\}/g;
    if (matRe.test(src)) {
      return src.replace(/\\begin\{(p|b|v|)matrix\}([\s\S]*?)\\end\{\1matrix\}/g, (_, kind, body) => {
        const rows = body.trim().split(/\\\\/).map(r =>
          '<tr>' + r.split('&').map(cell => `<td>${renderLatexExpr(cell)}</td>`).join('') + '</tr>'
        ).join('');
        const l = kind === 'b' ? '[' : (kind === 'v' ? '|' : '(');
        const r = kind === 'b' ? ']' : (kind === 'v' ? '|' : ')');
        return `<span class="sp-math-mat"><span class="sp-math-br">${l}</span><table>${rows}</table><span class="sp-math-br">${r}</span></span>`;
      });
    }

    let out = '';
    let i = 0;
    while (i < src.length) {
      const ch = src[i];
      if (ch === '\\') {
        if (src[i + 1] === '\\') { out += '<br/>'; i += 2; continue; }
        let j = i + 1;
        while (j < src.length && /[A-Za-z]/.test(src[j])) j++;
        if (j === i + 1 && j < src.length) {
          const sym = src[j];
          out += MATH_SYMS[sym] || escHtml(sym);
          i = j + 1;
          continue;
        }
        const cmd = src.slice(i + 1, j);
        i = j;
        if (cmd === 'frac' || cmd === 'dfrac' || cmd === 'tfrac') {
          const num = readGroup(src, i);
          const den = readGroup(src, num.next);
          i = den.next;
          out += `<span class="sp-mfrac"><span class="sp-mnum">${renderLatexExpr(num.content)}</span><span class="sp-mden">${renderLatexExpr(den.content)}</span></span>`;
        } else if (cmd === 'sqrt') {
          let idxHtml = '';
          while (i < src.length && src[i] === ' ') i++;
          if (src[i] === '[') {
            const close = src.indexOf(']', i);
            if (close !== -1) {
              idxHtml = `<sup class="sp-mroot-idx">${renderLatexExpr(src.slice(i + 1, close))}</sup>`;
              i = close + 1;
            }
          }
          const body = readGroup(src, i);
          i = body.next;
          out += `${idxHtml}<span class="sp-msqrt"><span class="sp-mrad">√</span><span class="sp-mrad-body">${renderLatexExpr(body.content)}</span></span>`;
        } else if (cmd === 'text' || cmd === 'mathrm') {
          const g = readGroup(src, i);
          i = g.next;
          out += `<span class="sp-mtext">${escHtml(g.content)}</span>`;
        } else if (cmd === 'mathbf' || cmd === 'boldsymbol') {
          const g = readGroup(src, i);
          i = g.next;
          out += `<b>${renderLatexExpr(g.content)}</b>`;
        } else if (cmd === 'overline' || cmd === 'bar') {
          const g = readGroup(src, i);
          i = g.next;
          out += `<span class="sp-mover">${renderLatexExpr(g.content)}</span>`;
        } else if (cmd === 'vec') {
          const g = readGroup(src, i);
          i = g.next;
          out += `<span class="sp-mvec">${renderLatexExpr(g.content)}</span>`;
        } else if (cmd === 'left' || cmd === 'right') {
          // Consume following delimiter cleanly
          while (i < src.length && src[i] === ' ') i++;
          if (i < src.length && src[i] !== '.') {
            out += escHtml(src[i]);
          }
          i++;
        } else if (MATH_SYMS[cmd]) {
          const isBigOp = cmd === 'sum' || cmd === 'prod' || cmd === 'int' || cmd === 'lim';
          out += isBigOp ? `<span class="sp-mbigop">${MATH_SYMS[cmd]}</span>` : MATH_SYMS[cmd];
        } else {
          out += `<span class="sp-mfunc">${escHtml(cmd)}</span>`;
        }
      } else if (ch === '^') {
        const g = readGroup(src, i + 1);
        i = g.next;
        out += `<sup>${renderLatexExpr(g.content)}</sup>`;
      } else if (ch === '_') {
        const g = readGroup(src, i + 1);
        i = g.next;
        out += `<sub>${renderLatexExpr(g.content)}</sub>`;
      } else if (ch === '{' || ch === '}') {
        i++;
      } else {
        out += escHtml(ch);
        i++;
      }
    }
    return out;
  }

  function renderRichText(text) {
    const raw = String(text || '');
    if (!raw) return '';
    // Split on $$...$$ first, then $...$
    let out = '';
    let idx = 0;
    const re = /\$\$([\s\S]+?)\$\$|\$([^\n$]+?)\$/g;
    let m;
    while ((m = re.exec(raw)) !== null) {
      if (m.index > idx) {
        out += escHtml(raw.slice(idx, m.index)).replace(/\n/g, '<br/>');
      }
      if (m[1] !== undefined) {
        out += `<div class="sp-math-display">${renderLatexExpr(m[1])}</div>`;
      } else {
        out += `<span class="sp-math-inline">${renderLatexExpr(m[2])}</span>`;
      }
      idx = re.lastIndex;
    }
    if (idx < raw.length) {
      out += escHtml(raw.slice(idx)).replace(/\n/g, '<br/>');
    }
    return out;
  }

  // -------------------------------------------------------------------------
  // Built-in Offline Syntax Highlighter (Python / JS / TS / Rust / C++ / SQL / Java / Go / HTML)
  // -------------------------------------------------------------------------
  const CODE_KEYWORDS = new Set([
    'def', 'class', 'return', 'if', 'elif', 'else', 'for', 'while', 'in', 'not', 'and', 'or', 'is', 'None', 'True', 'False', 'import', 'from', 'as', 'with', 'try', 'except', 'finally', 'raise', 'lambda', 'yield', 'async', 'await', 'pass', 'break', 'continue', 'global', 'nonlocal',
    'function', 'const', 'let', 'var', 'new', 'this', 'super', 'extends', 'export', 'default', 'switch', 'case', 'typeof', 'instanceof', 'null', 'undefined', 'true', 'false', 'interface', 'type', 'enum', 'implements',
    'fn', 'pub', 'struct', 'impl', 'trait', 'match', 'mut', 'ref', 'use', 'mod', 'crate', 'where', 'loop', 'move', 'unsafe', 'extern', 'Some', 'Option', 'Result', 'Ok', 'Err', 'Vec', 'String', 'Self', 'self',
    'int', 'float', 'double', 'char', 'bool', 'void', 'auto', 'static', 'public', 'private', 'protected', 'final', 'package', 'func', 'go', 'defer', 'chan', 'select', 'map', 'range', 'include', 'namespace', 'std', 'template', 'typename',
    'SELECT', 'FROM', 'WHERE', 'JOIN', 'LEFT', 'RIGHT', 'INNER', 'ON', 'GROUP', 'BY', 'ORDER', 'LIMIT', 'INSERT', 'INTO', 'VALUES', 'UPDATE', 'SET', 'DELETE', 'CREATE', 'TABLE', 'AS', 'AND', 'OR', 'NOT', 'NULL', 'DISTINCT', 'HAVING', 'COUNT', 'SUM', 'AVG'
  ]);

  function highlightCodeLine(line, lang) {
    const isPy = lang === 'python' || lang === 'py';
    const isSql = lang === 'sql';
    let out = '';
    let i = 0;
    const n = line.length;
    while (i < n) {
      const ch = line[i];
      // Comments
      if ((isPy && ch === '#') || (isSql && ch === '-' && line[i + 1] === '-') || (!isPy && !isSql && ch === '/' && line[i + 1] === '/')) {
        out += `<span class="tok-cmt">${escHtml(line.slice(i))}</span>`;
        break;
      }
      // Blank placeholder ___
      if (ch === '_' && line.slice(i, i + 3) === '___') {
        let j = i;
        while (j < n && line[j] === '_') j++;
        out += `<span class="tok-blank">${escHtml(line.slice(i, j))}</span>`;
        i = j;
        continue;
      }
      // Strings
      if (ch === '"' || ch === "'" || ch === '`') {
        let j = i + 1;
        while (j < n && line[j] !== ch) {
          if (line[j] === '\\') j++;
          j++;
        }
        if (j < n) j++;
        out += `<span class="tok-str">${escHtml(line.slice(i, j))}</span>`;
        i = j;
        continue;
      }
      // Numbers
      if (/[0-9]/.test(ch) && (i === 0 || !/[A-Za-z0-9_]/.test(line[i - 1]))) {
        let j = i + 1;
        while (j < n && /[0-9a-fA-Fx._]/.test(line[j])) j++;
        out += `<span class="tok-num">${escHtml(line.slice(i, j))}</span>`;
        i = j;
        continue;
      }
      // Identifiers & Keywords
      if (/[A-Za-z_@]/.test(ch)) {
        let j = i + 1;
        while (j < n && /[A-Za-z0-9_]/.test(line[j])) j++;
        const word = line.slice(i, j);
        if (ch === '@') {
          out += `<span class="tok-dec">${escHtml(word)}</span>`;
        } else if (CODE_KEYWORDS.has(word) || (isSql && CODE_KEYWORDS.has(word.toUpperCase()))) {
          out += `<span class="tok-kw">${escHtml(word)}</span>`;
        } else if (line[j] === '(') {
          out += `<span class="tok-fn">${escHtml(word)}</span>`;
        } else {
          out += escHtml(word);
        }
        i = j;
        continue;
      }
      out += escHtml(ch);
      i++;
    }
    return out || '&nbsp;';
  }

  function renderCodeBlock(code, lang, title) {
    const cleanLang = (lang || 'python').toLowerCase();
    const lines = String(code || '').replace(/\r\n/g, '\n').split('\n');
    const bodyHtml = lines.map((ln, idx) =>
      `<div class="sp-code-ln"><span class="sp-ln-no">${idx + 1}</span><span class="sp-ln-txt">${highlightCodeLine(ln, cleanLang)}</span></div>`
    ).join('');
    const encoded = encodeURIComponent(code || '');
    return `
      <div class="sp-code-box" onclick="event.stopPropagation()">
        <div class="sp-code-head">
          <span class="mono">${escHtml(title || cleanLang.toUpperCase())}</span>
          <button type="button" class="sp-copy-btn" onclick="StudyPopCards.copyText(decodeURIComponent('${encoded}'), this)">${escHtml(ct('copy'))}</button>
        </div>
        <div class="sp-code-body mono">${bodyHtml}</div>
      </div>`;
  }

  function copyText(text, btn) {
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).catch(() => {});
    }
    if (btn) {
      const old = btn.textContent;
      btn.textContent = ct('copied');
      setTimeout(() => { btn.textContent = old; }, 1400);
    }
  }

  // -------------------------------------------------------------------------
  // Cloze Rendering (`{{c1::answer::hint}}`) + Math support inside Cloze
  // -------------------------------------------------------------------------
  function renderClozeHtml(text, activeIndex, flipped) {
    const target = activeIndex > 0 ? activeIndex : 1;
    const raw = String(text || '');
    return raw.replace(/\{\{c(\d+)::([\s\S]*?)\}\}/gi, (_, numStr, inner) => {
      const num = parseInt(numStr, 10);
      const parts = inner.split('::');
      const ans = parts[0] || '';
      const hint = parts[1] || '';
      if (num !== target) {
        return renderRichText(ans);
      }
      if (flipped) {
        return `<span class="sp-cloze-reveal">${renderRichText(ans)}</span>`;
      }
      return `<span class="sp-cloze-blank">[ ${escHtml(hint || '···')} ]</span>`;
    });
  }

  function renderTypingDiff(typed, expected) {
    const a = String(typed || '').trim();
    const b = String(expected || '').trim();
    if (!a) return `<span class="sp-diff-miss">${escHtml(b)}</span>`;
    if (a.toLowerCase() === b.toLowerCase()) {
      return `<span class="sp-diff-ok">✓ ${escHtml(b)}</span>`;
    }
    let out = '';
    const maxL = Math.max(a.length, b.length);
    for (let i = 0; i < maxL; i++) {
      const ca = a[i] || '';
      const cb = b[i] || '';
      if (ca && cb && ca.toLowerCase() === cb.toLowerCase()) {
        out += `<span class="sp-diff-ok">${escHtml(cb)}</span>`;
      } else {
        if (ca) out += `<span class="sp-diff-err">${escHtml(ca)}</span>`;
        if (cb) out += `<span class="sp-diff-exp">${escHtml(cb)}</span>`;
      }
    }
    return out;
  }

  // Deterministic Fisher-Yates shuffle helper for ordering & matching cards
  function ensureShuffledIndices(len, seedStr) {
    const arr = Array.from({ length: len }, (_, i) => i);
    if (len <= 1) return arr;
    let h = 2166136261;
    const s = String(seedStr || '') + '_' + Math.floor(Date.now() / 60000);
    for (let i = 0; i < s.length; i++) {
      h ^= s.charCodeAt(i);
      h = Math.imul(h, 16777619);
    }
    for (let i = len - 1; i > 0; i--) {
      h = (Math.imul(h, 1664525) + 1013904223) >>> 0;
      const j = h % (i + 1);
      [arr[i], arr[j]] = [arr[j], arr[i]];
    }
    // Avoid identical original order if possible
    if (arr.every((v, i) => v === i) && len >= 2) {
      [arr[0], arr[1]] = [arr[1], arr[0]];
    }
    return arr;
  }

  // Lightbox viewer
  function ensureLightbox() {
    let lb = document.getElementById('sp-lightbox');
    if (!lb) {
      lb = document.createElement('div');
      lb.id = 'sp-lightbox';
      lb.style.cssText = 'position:fixed;inset:0;z-index:9999;background:rgba(8,12,18,0.92);backdrop-filter:blur(8px);display:none;align-items:center;justify-content:center;padding:24px;cursor:zoom-out;';
      lb.innerHTML = '<img id="sp-lightbox-img" style="max-width:95vw;max-height:92vh;object-fit:contain;border-radius:14px;box-shadow:0 24px 64px rgba(0,0,0,0.6);" />';
      lb.addEventListener('click', () => { lb.style.display = 'none'; });
      document.body.appendChild(lb);
    }
    return lb;
  }

  function openLightbox(src) {
    if (!src) return;
    const lb = ensureLightbox();
    document.getElementById('sp-lightbox-img').src = src;
    lb.style.display = 'flex';
  }

  function setMediaRate(elId, rate, btn) {
    const m = document.getElementById(elId);
    if (m) m.playbackRate = rate;
    if (btn && btn.parentElement) {
      btn.parentElement.querySelectorAll('.sp-spd-btn').forEach(b => b.classList.remove('active'));
      btn.classList.add('active');
    }
  }

  function toggleVideoLoop(elId, btn) {
    const v = document.getElementById(elId);
    if (!v) return;
    v.loop = !v.loop;
    if (btn) btn.classList.toggle('active', v.loop);
  }

  // -------------------------------------------------------------------------
  // Unified Card Body Renderer (All Phase 1 + Phase 2 Types)
  // -------------------------------------------------------------------------
  function renderCardBody(card, stateObj, callbacks) {
    const kind = card.kind === 'mandala' ? 'image_card' : (card.kind || 'word');
    const flipped = !!stateObj.flipped;
    const frontUrl = mediaUrl(card.front_image);
    const backUrl = mediaUrl(card.back_image);
    const audioUrl = mediaUrl(card.audio_file);
    const videoUrl = mediaUrl(card.video_file);
    const LETTERS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ';

    // 1. UNIFIED IMAGE CARD (Handles Mandala Front/Back Flip AND General Image Recognition!)
    if (kind === 'image_card') {
      const hasBackImg = !!backUrl;
      const showFrontNow = !flipped || !!stateObj.imagePeekFront || !hasBackImg;
      const glanceSec = Number(card.mandala_glance_sec) || 0;
      const activeSrc = showFrontNow ? frontUrl : backUrl;

      const stageHtml = activeSrc
        ? `<div class="sp-mandala-stage">
             <img src="${escHtml(activeSrc)}" class="sp-mandala-img" alt="Card Image" ondblclick="event.stopPropagation(); StudyPopCards.openLightbox(this.src)" />
             <button class="sp-zoom-btn" onclick="event.stopPropagation(); StudyPopCards.openLightbox(this.previousElementSibling.src)" title="${escHtml(ct('zoom'))}">🔍</button>
           </div>`
        : `<div class="sp-empty-media">${escHtml(ct('noImg'))}</div>`;

      const modeBadge = hasBackImg
        ? (!flipped
          ? `<span class="sp-pill-emerald">${IMG_ICON_SVG}${escHtml(ct('frontImg'))}${glanceSec > 0 ? ` (${glanceSec}${escHtml(ct('glanceUnit'))})` : ''}</span>`
          : (stateObj.imagePeekFront
            ? `<span class="sp-pill-emerald">${escHtml(ct('cmpFront'))}</span>`
            : `<span class="sp-pill-outline">${IMG_ICON_SVG}${escHtml(ct('backImg'))}</span>`))
        : '';

      const controls = flipped && hasBackImg && frontUrl
        ? `<div class="sp-mandala-bar" onclick="event.stopPropagation()">
             <button class="sp-mini-btn" onclick="${callbacks.toggleImagePeek}()">${stateObj.imagePeekFront ? IMG_ICON_SVG + escHtml(ct('toBackImg')) : escHtml(ct('cmpFront'))}</button>
           </div>`
        : (!flipped ? `<div class="sp-flip-hint">${escHtml(ct('flipImgHint'))}</div>` : '');

      return `
        <div class="sp-card-body sp-mandala-wrap">
          ${modeBadge ? `<div style="margin-bottom:4px;">${modeBadge}</div>` : ''}
          ${stageHtml}
          ${card.text ? `<div class="sp-caption">${renderRichText(card.text)}</div>` : ''}
          ${controls}
          ${flipped && card.translation ? `<div class="sp-meaning-sub">${renderRichText(card.translation)}</div>` : ''}
          ${flipped && card.note ? `<div class="fc-note-box">💡 ${renderRichText(card.note)}</div>` : ''}
        </div>`;
    }

    // 2. IMAGE OCCLUSION
    if (kind === 'image_occlusion') {
      const boxes = Array.isArray(card.occlusions) ? card.occlusions : [];
      const revealedSet = stateObj.revealedBoxes || new Set();
      const overlayHtml = boxes.map((b, i) => {
        const isRev = flipped || revealedSet.has(b.id || String(i));
        const bid = escHtml(b.id || String(i));
        return `<div class="sp-occ-box ${isRev ? 'revealed' : ''}"
          style="left:${(b.x * 100).toFixed(2)}%;top:${(b.y * 100).toFixed(2)}%;width:${(b.w * 100).toFixed(2)}%;height:${(b.h * 100).toFixed(2)}%;"
          onclick="event.stopPropagation(); ${callbacks.toggleOcc}('${bid}')">
          <span>${isRev ? '' : escHtml(b.label || (i + 1))}</span>
        </div>`;
      }).join('');
      return `
        <div class="sp-card-body">
          ${card.text ? `<div class="sp-q-title">${renderRichText(card.text)}</div>` : ''}
          <div class="sp-occ-wrap" onclick="event.stopPropagation()">
            <img src="${escHtml(frontUrl)}" class="sp-mandala-img" alt="Occlusion" />
            ${overlayHtml}
          </div>
          ${!flipped ? `<div class="sp-flip-hint">${escHtml(ct('occHint'))}</div>` : ''}
          ${flipped && card.translation ? `<div class="sp-meaning-sub">${renderRichText(card.translation)}</div>` : ''}
          ${flipped && card.note ? `<div class="fc-note-box">💡 ${renderRichText(card.note)}</div>` : ''}
        </div>`;
    }

    // 3. SINGLE CHOICE (MCQ) & MULTIPLE CHOICE (MULTI-MCQ)
    if (kind === 'mcq' || kind === 'multi_mcq') {
      const opts = Array.isArray(card.options) ? card.options : [];
      const correctSet = new Set(Array.isArray(card.correct_indices) ? card.correct_indices : [0]);
      const pickedSet = stateObj.mcqPicked instanceof Set ? stateObj.mcqPicked : new Set();
      const submitted = flipped || !!stateObj.mcqSubmitted;

      const optHtml = opts.map((opt, idx) => {
        const isPicked = pickedSet.has(idx);
        const isCorr = correctSet.has(idx);
        let cls = 'sp-opt-btn';
        if (submitted) {
          if (isCorr && isPicked) cls += ' opt-correct';
          else if (isCorr && !isPicked) cls += ' opt-missed';
          else if (!isCorr && isPicked) cls += ' opt-wrong';
        } else if (isPicked) {
          cls += ' opt-selected';
        }
        return `<button type="button" class="${cls}" onclick="event.stopPropagation(); ${callbacks.pickMcq}(${idx}, ${kind === 'multi_mcq'})">
          <span class="sp-opt-tag mono">${LETTERS[idx] || (idx + 1)}</span>
          <span class="sp-opt-txt">${renderRichText(opt)}</span>
          ${submitted ? `<span class="sp-opt-mark">${isCorr ? '✓' : (isPicked ? '✗' : '')}</span>` : ''}
        </button>`;
      }).join('');

      let verdictHtml = '';
      if (submitted) {
        const exactMatch = pickedSet.size === correctSet.size && [...correctSet].every(i => pickedSet.has(i));
        const ansLetters = [...correctSet].sort((a, b) => a - b).map(i => LETTERS[i] || (i + 1)).join(', ');
        verdictHtml = `<div class="sp-tf-verdict ${pickedSet.size === 0 ? '' : (exactMatch ? 'ok' : 'err')}">
          ${pickedSet.size > 0 ? (exactMatch ? escHtml(ct('exactRight')) : escHtml(ct('wrongAns'))) : ''}${escHtml(ct('stdAns'))}<b>${ansLetters}</b>
        </div>`;
      }

      return `
        <div class="sp-card-body">
          ${frontUrl ? `<div class="sp-img-inline"><img src="${escHtml(frontUrl)}" onclick="event.stopPropagation(); StudyPopCards.openLightbox(this.src)" /></div>` : ''}
          <div class="sp-q-title">${renderRichText(card.text)}</div>
          <div class="sp-opt-list" onclick="event.stopPropagation()">${optHtml}</div>
          ${kind === 'multi_mcq' && !submitted ? `
            <div onclick="event.stopPropagation()" style="margin-top:4px;">
              <button type="button" class="sp-action-btn" onclick="${callbacks.submitMcq}()">${escHtml(ct('submitMulti'))}</button>
            </div>` : ''}
          ${verdictHtml}
          ${submitted && card.translation ? `<div class="sp-meaning-sub">${renderRichText(card.translation)}</div>` : ''}
          ${submitted && card.note ? `<div class="fc-note-box">💡 ${renderRichText(card.note)}</div>` : ''}
        </div>`;
    }

    // 4. MATH FORMULA / CALCULATION
    if (kind === 'math') {
      return `
        <div class="sp-card-body">
          <div class="sp-math-card-q">${renderRichText(card.text)}</div>
          ${frontUrl ? `<div class="sp-img-inline"><img src="${escHtml(frontUrl)}" onclick="event.stopPropagation(); StudyPopCards.openLightbox(this.src)" /></div>` : ''}
          ${!flipped ? `<div class="sp-flip-hint">${escHtml(ct('mathHint'))}</div>` : `
            <div class="fc-hairline"></div>
            <div class="sp-math-card-a">${renderRichText(card.translation || '—')}</div>
            ${backUrl ? `<div class="sp-img-inline" style="margin-top:6px;"><img src="${escHtml(backUrl)}" onclick="event.stopPropagation(); StudyPopCards.openLightbox(this.src)" /></div>` : ''}
            ${card.note ? `<div class="fc-note-box">💡 ${renderRichText(card.note)}</div>` : ''}
          `}
        </div>`;
    }

    // 5. AUDIO / LISTENING CARD
    if (kind === 'audio') {
      const aid = 'sp-aud-' + (card.id || 'cur').replace(/[^a-zA-Z0-9_-]/g, '');
      return `
        <div class="sp-card-body">
          <div class="sp-audio-box" onclick="event.stopPropagation()">
            <div style="font-size:13px;font-weight:700;color:var(--primary-bright,#10b981);margin-bottom:8px;">${escHtml(ct('audioTitle'))}</div>
            ${audioUrl ? `
              <audio id="${aid}" controls preload="metadata" src="${escHtml(audioUrl)}" style="width:100%;max-width:460px;"></audio>
              <div class="sp-media-bar">
                <button type="button" class="sp-spd-btn" onclick="StudyPopCards.setMediaRate('${aid}', 0.75, this)">0.75x</button>
                <button type="button" class="sp-spd-btn active" onclick="StudyPopCards.setMediaRate('${aid}', 1.0, this)">1.0x</button>
                <button type="button" class="sp-spd-btn" onclick="StudyPopCards.setMediaRate('${aid}', 1.25, this)">1.25x</button>
              </div>` : `
              <button type="button" class="sp-action-btn" onclick="${callbacks.speak}()">${escHtml(ct('playTts'))}</button>
              <div style="font-size:11.5px;color:var(--muted);margin-top:6px;">${escHtml(ct('audioFallback'))}</div>`}
          </div>
          ${frontUrl ? `<div class="sp-img-inline"><img src="${escHtml(frontUrl)}" onclick="event.stopPropagation(); StudyPopCards.openLightbox(this.src)" /></div>` : ''}
          ${!flipped ? `<div class="sp-flip-hint">${escHtml(ct('audioHint'))}</div>` : `
            <div class="fc-hairline"></div>
            ${card.text ? `<div class="fc-word is-sent">${renderRichText(card.text)}</div>` : ''}
            ${card.phonetic ? `<div class="fc-ipa mono">${escHtml(card.phonetic)}</div>` : ''}
            ${card.translation ? `<div class="sp-meaning-sub">${renderRichText(card.translation)}</div>` : ''}
            ${card.note ? `<div class="fc-note-box">💡 ${renderRichText(card.note)}</div>` : ''}
          `}
        </div>`;
    }

    // 6. VIDEO LEARNING CARD
    if (kind === 'video') {
      const vid = 'sp-vid-' + (card.id || 'cur').replace(/[^a-zA-Z0-9_-]/g, '');
      return `
        <div class="sp-card-body">
          ${card.text ? `<div class="sp-q-title">${renderRichText(card.text)}</div>` : ''}
          ${videoUrl ? `
            <div class="sp-video-wrap" onclick="event.stopPropagation()">
              <video id="${vid}" controls playsinline preload="metadata" src="${escHtml(videoUrl)}" class="sp-video-el"></video>
              <div class="sp-media-bar">
                <button type="button" class="sp-spd-btn" onclick="StudyPopCards.setMediaRate('${vid}', 0.5, this)">0.5x</button>
                <button type="button" class="sp-spd-btn" onclick="StudyPopCards.setMediaRate('${vid}', 0.75, this)">0.75x</button>
                <button type="button" class="sp-spd-btn active" onclick="StudyPopCards.setMediaRate('${vid}', 1.0, this)">1.0x</button>
                <button type="button" class="sp-spd-btn" onclick="StudyPopCards.setMediaRate('${vid}', 1.5, this)">1.5x</button>
                <button type="button" class="sp-spd-btn" onclick="StudyPopCards.toggleVideoLoop('${vid}', this)">${escHtml(ct('loop'))}</button>
              </div>
            </div>` : `<div class="sp-empty-media">${escHtml(ct('noVideo'))}</div>`}
          ${!flipped ? `<div class="sp-flip-hint">${escHtml(ct('videoHint'))}</div>` : `
            <div class="fc-hairline"></div>
            ${card.translation ? `<div class="sp-meaning-sub">${renderRichText(card.translation)}</div>` : ''}
            ${card.note ? `<div class="fc-note-box">💡 ${renderRichText(card.note)}</div>` : ''}
          `}
        </div>`;
    }

    // 7. ORDERING CARD
    if (kind === 'ordering') {
      const items = Array.isArray(card.order_items) ? card.order_items : [];
      if (!Array.isArray(stateObj.orderArr) || stateObj.orderArr.length !== items.length) {
        stateObj.orderArr = ensureShuffledIndices(items.length, card.id || card.text);
      }
      const checked = flipped || !!stateObj.orderChecked;
      const rowsHtml = stateObj.orderArr.map((origIdx, pos) => {
        const ok = origIdx === pos;
        let cls = 'sp-order-row';
        if (checked) cls += ok ? ' opt-correct' : ' opt-wrong';
        return `<div class="${cls}" onclick="event.stopPropagation()">
          <span class="sp-opt-tag mono">${pos + 1}</span>
          <span class="sp-opt-txt">${renderRichText(items[origIdx] || '')}</span>
          ${!checked ? `<div class="sp-order-ops">
            <button type="button" class="sp-mini-btn" ${pos === 0 ? 'disabled' : ''} onclick="${callbacks.moveOrder}(${pos}, -1)">↑</button>
            <button type="button" class="sp-mini-btn" ${pos === items.length - 1 ? 'disabled' : ''} onclick="${callbacks.moveOrder}(${pos}, 1)">↓</button>
          </div>` : `<span class="sp-opt-mark mono">${ok ? '✓' : escHtml(ct('shouldBe')) + (origIdx + 1)}</span>`}
        </div>`;
      }).join('');

      const allRight = checked && stateObj.orderArr.every((origIdx, pos) => origIdx === pos);
      return `
        <div class="sp-card-body">
          <div class="sp-q-title">${renderRichText(card.text || ct('orderPrompt'))}</div>
          <div class="sp-opt-list">${rowsHtml}</div>
          ${!checked ? `<div onclick="event.stopPropagation()"><button type="button" class="sp-action-btn" onclick="${callbacks.checkOrder}()">${escHtml(ct('checkOrder'))}</button></div>` : `
            <div class="sp-tf-verdict ${allRight ? 'ok' : 'err'}">${escHtml(allRight ? ct('orderOk') : ct('orderErr'))}</div>
            ${!allRight ? `<div class="fc-note-box">${items.map((it, i) => `<div><b>${i + 1}.</b> ${renderRichText(it)}</div>`).join('')}</div>` : ''}
            ${card.translation ? `<div class="sp-meaning-sub">${renderRichText(card.translation)}</div>` : ''}
            ${card.note ? `<div class="fc-note-box">💡 ${renderRichText(card.note)}</div>` : ''}
          `}
        </div>`;
    }

    // 8. MATCHING CARD
    if (kind === 'matching') {
      const pairs = Array.isArray(card.match_pairs) ? card.match_pairs : [];
      if (!Array.isArray(stateObj.matchRightOrder) || stateObj.matchRightOrder.length !== pairs.length) {
        stateObj.matchRightOrder = ensureShuffledIndices(pairs.length, 'm_' + (card.id || card.text));
      }
      if (!(stateObj.matchedSet instanceof Set)) stateObj.matchedSet = new Set();
      const selLeft = stateObj.matchSelLeft;
      const wrongFlash = stateObj.matchWrong || '';

      const leftHtml = pairs.map((p, i) => {
        const done = flipped || stateObj.matchedSet.has(i);
        const active = !done && selLeft === i;
        return `<button type="button" class="sp-match-item ${done ? 'matched' : ''} ${active ? 'active' : ''}"
          onclick="event.stopPropagation(); ${callbacks.pickMatch}('L', ${i})">
          <span class="sp-opt-tag mono">${i + 1}</span>
          <span>${renderRichText(p.left)}</span>
        </button>`;
      }).join('');

      const rightHtml = stateObj.matchRightOrder.map((origIdx) => {
        const p = pairs[origIdx] || { right: '' };
        const done = flipped || stateObj.matchedSet.has(origIdx);
        const isWrong = wrongFlash === 'R' + origIdx;
        return `<button type="button" class="sp-match-item ${done ? 'matched' : ''} ${isWrong ? 'opt-wrong' : ''}"
          onclick="event.stopPropagation(); ${callbacks.pickMatch}('R', ${origIdx})">
          ${done ? `<span class="sp-opt-tag mono">${origIdx + 1}</span>` : ''}
          <span>${renderRichText(p.right)}</span>
        </button>`;
      }).join('');

      return `
        <div class="sp-card-body">
          <div class="sp-q-title">${renderRichText(card.text || ct('matchPrompt'))}</div>
          <div class="sp-match-grid" onclick="event.stopPropagation()">
            <div class="sp-match-col">${leftHtml}</div>
            <div class="sp-match-col">${rightHtml}</div>
          </div>
          ${!flipped ? `<div class="sp-flip-hint">${escHtml(ct('matchProg'))} ${stateObj.matchedSet.size} / ${pairs.length} ${escHtml(ct('matchUnit'))}</div>` : `
            <div class="sp-tf-verdict ok">${escHtml(ct('matchAll'))}</div>
            ${card.note ? `<div class="fc-note-box">💡 ${renderRichText(card.note)}</div>` : ''}
          `}
        </div>`;
    }

    // 9. PROGRAMMING / CODE CARD
    if (kind === 'code') {
      const lang = card.code_lang || 'python';
      const hasAns = !!(card.code_answer || '').trim();
      const typedVal = stateObj.typedVal || '';
      return `
        <div class="sp-card-body">
          ${card.text ? `<div class="sp-q-title">${renderRichText(card.text)}</div>` : ''}
          ${card.code_snippet ? renderCodeBlock(card.code_snippet, lang, lang.toUpperCase() + ' · ' + ct('codeQ')) : ''}
          ${!flipped ? `
            ${hasAns ? `<div style="width:100%;" onclick="event.stopPropagation()">
              <input id="sp-type-inp" class="sp-type-input mono" autocomplete="off" value="${escHtml(typedVal)}" placeholder="${escHtml(ct('codeInpPh'))}"
                oninput="${callbacks.onTypeInput}(this.value)"
                onkeydown="if(event.key==='Enter'){event.preventDefault();${callbacks.flip}();}" />
            </div>` : ''}
            <div class="sp-flip-hint">${escHtml(ct('codeHint'))}</div>
          ` : `
            <div class="fc-hairline"></div>
            ${hasAns ? renderCodeBlock(card.code_answer, lang, lang.toUpperCase() + ' · ' + ct('codeA')) : ''}
            ${card.translation ? `<div class="sp-meaning-sub">${renderRichText(card.translation)}</div>` : ''}
            ${card.note ? `<div class="fc-note-box">💡 ${renderRichText(card.note)}</div>` : ''}
          `}
        </div>`;
    }

    // 10. SCENARIO APPLICATION CARD
    if (kind === 'scenario') {
      return `
        <div class="sp-card-body">
          ${card.scenario_context ? `<div class="sp-scenario-box"><b>${escHtml(ct('scenCtx'))}</b><div style="margin-top:4px;">${renderRichText(card.scenario_context)}</div></div>` : ''}
          ${frontUrl ? `<div class="sp-img-inline"><img src="${escHtml(frontUrl)}" onclick="event.stopPropagation(); StudyPopCards.openLightbox(this.src)" /></div>` : ''}
          ${card.text ? `<div class="sp-q-title">❓ ${renderRichText(card.text)}</div>` : ''}
          ${!flipped ? `<div class="sp-flip-hint">${escHtml(ct('scenHint'))}</div>` : `
            <div class="fc-hairline"></div>
            <div class="sp-scenario-ans"><b>${escHtml(ct('scenAns'))}</b><div style="margin-top:4px;">${renderRichText(card.translation || '—')}</div></div>
            ${backUrl ? `<div class="sp-img-inline" style="margin-top:6px;"><img src="${escHtml(backUrl)}" onclick="event.stopPropagation(); StudyPopCards.openLightbox(this.src)" /></div>` : ''}
            ${card.note ? `<div class="fc-note-box">💡 ${renderRichText(card.note)}</div>` : ''}
          `}
        </div>`;
    }

    // 11. CLOZE / MULTI-CLOZE
    if (kind === 'cloze') {
      const clozeHtml = renderClozeHtml(card.text, card.cloze_index || 1, flipped);
      return `
        <div class="sp-card-body">
          ${frontUrl ? `<div class="sp-img-inline"><img src="${escHtml(frontUrl)}" onclick="event.stopPropagation(); StudyPopCards.openLightbox(this.src)" /></div>` : ''}
          <div class="sp-cloze-text">${clozeHtml}</div>
          ${!flipped ? `<div class="sp-flip-hint">${escHtml(ct('clozeHint'))}${card.cloze_index || 1}</div>` : ''}
          ${flipped && card.translation ? `<div class="fc-hairline"></div><div class="fc-meaning">${renderRichText(card.translation)}</div>` : ''}
          ${flipped && card.note ? `<div class="fc-note-box">💡 ${renderRichText(card.note)}</div>` : ''}
        </div>`;
    }

    // 12. TRUE / FALSE
    if (kind === 'true_false') {
      const correctAns = card.tf_answer !== false;
      const picked = stateObj.tfPicked;
      const showRes = flipped || (picked !== null && picked !== undefined);
      let verdictHtml = '';
      if (showRes) {
        const right = picked === correctAns;
        const ansStr = correctAns ? ct('tfTrueFull') : ct('tfFalseFull');
        verdictHtml = `<div class="sp-tf-verdict ${picked === null || picked === undefined ? '' : (right ? 'ok' : 'err')}">
          ${picked !== null && picked !== undefined ? (right ? escHtml(ct('tfRight')) : escHtml(ct('wrongAns'))) : ''}${escHtml(ct('stdAns'))}<b>${escHtml(ansStr)}</b>
        </div>`;
      }
      return `
        <div class="sp-card-body">
          ${frontUrl ? `<div class="sp-img-inline"><img src="${escHtml(frontUrl)}" onclick="event.stopPropagation(); StudyPopCards.openLightbox(this.src)" /></div>` : ''}
          <div class="fc-word is-sent">${renderRichText(card.text)}</div>
          <div class="sp-tf-btns" onclick="event.stopPropagation()">
            <button class="sp-tf-btn ${picked === true ? 'picked' : ''} ${showRes && correctAns ? 'is-ans' : ''}" onclick="${callbacks.pickTf}(true)">${escHtml(ct('tfTrue'))}</button>
            <button class="sp-tf-btn ${picked === false ? 'picked' : ''} ${showRes && !correctAns ? 'is-ans' : ''}" onclick="${callbacks.pickTf}(false)">${escHtml(ct('tfFalse'))}</button>
          </div>
          ${verdictHtml}
          ${showRes && card.translation ? `<div class="sp-meaning-sub">${renderRichText(card.translation)}</div>` : ''}
          ${showRes && card.note ? `<div class="fc-note-box">💡 ${renderRichText(card.note)}</div>` : ''}
        </div>`;
    }

    // 13. TYPING ANSWER
    if (kind === 'typing') {
      const expected = card.expected_input || card.text;
      const promptTxt = card.expected_input ? card.text : (card.translation || ct('typePrompt'));
      const typedVal = stateObj.typedVal || '';
      return `
        <div class="sp-card-body">
          ${frontUrl ? `<div class="sp-img-inline"><img src="${escHtml(frontUrl)}" onclick="event.stopPropagation(); StudyPopCards.openLightbox(this.src)" /></div>` : ''}
          <div class="sp-q-title" style="font-size:20px;">${renderRichText(promptTxt)}</div>
          ${!flipped ? `
            <div style="width:100%;max-width:420px;margin-top:14px;" onclick="event.stopPropagation()">
              <input id="sp-type-inp" class="sp-type-input mono" autocomplete="off" value="${escHtml(typedVal)}" placeholder="${escHtml(ct('typePh'))}"
                oninput="${callbacks.onTypeInput}(this.value)"
                onkeydown="if(event.key==='Enter'){event.preventDefault();${callbacks.flip}();}" />
            </div>
          ` : `
            <div class="fc-hairline"></div>
            <div class="sp-diff-box mono">${renderTypingDiff(typedVal, expected)}</div>
            ${card.expected_input && card.translation ? `<div class="sp-meaning-sub">${renderRichText(card.translation)}</div>` : ''}
            ${card.note ? `<div class="fc-note-box">💡 ${renderRichText(card.note)}</div>` : ''}
          `}
        </div>`;
    }

    // 14. ERROR BOOK
    if (kind === 'error_book') {
      return `
        <div class="sp-card-body">
          ${card.text ? `<div class="sp-q-title">${renderRichText(card.text)}</div>` : ''}
          ${frontUrl ? `<div class="sp-img-inline"><img src="${escHtml(frontUrl)}" onclick="event.stopPropagation(); StudyPopCards.openLightbox(this.src)" /></div>` : ''}
          ${!flipped ? `<div class="sp-flip-hint">${escHtml(ct('errHint'))}</div>` : `
            <div class="fc-hairline"></div>
            ${card.error_reason ? `<div class="sp-err-box"><b>${escHtml(ct('errReason'))}</b> ${renderRichText(card.error_reason)}</div>` : ''}
            ${card.translation ? `<div class="fc-meaning" style="font-size:17px;">${renderRichText(card.translation)}</div>` : ''}
            ${backUrl ? `<div class="sp-img-inline" style="margin-top:8px;"><img src="${escHtml(backUrl)}" onclick="event.stopPropagation(); StudyPopCards.openLightbox(this.src)" /></div>` : ''}
            ${card.note ? `<div class="fc-note-box">💡 ${renderRichText(card.note)}</div>` : ''}
          `}
        </div>`;
    }

    // 15. BASIC / REVERSE / WORD / SENTENCE
    const isSent = kind === 'sentence' || kind === 'basic' || (card.text || '').length > 26;
    return `
      <div class="sp-card-body">
        ${frontUrl ? `<div class="sp-img-inline"><img src="${escHtml(frontUrl)}" onclick="event.stopPropagation(); StudyPopCards.openLightbox(this.src)" /></div>` : ''}
        ${card.text ? `<div class="fc-word ${isSent ? 'is-sent' : ''}">${renderRichText(card.text)}</div>` : ''}
        ${card.phonetic ? `<div class="fc-ipa mono">${escHtml(card.phonetic)}</div>` : ''}
        ${flipped ? `
          <div class="fc-hairline"></div>
          <div class="fc-meaning">${renderRichText(card.translation || '—')}</div>
          ${backUrl ? `<div class="sp-img-inline" style="margin-top:8px;"><img src="${escHtml(backUrl)}" onclick="event.stopPropagation(); StudyPopCards.openLightbox(this.src)" /></div>` : ''}
          ${card.pos_def ? `<div class="fc-gloss">${escHtml(card.pos_def)}</div>` : ''}
          ${card.note ? `<div class="fc-note-box">💡 ${renderRichText(card.note)}</div>` : ''}
        ` : `<div class="sp-flip-hint">${escHtml(ct('flipHint'))}</div>`}
      </div>`;
  }

  global.StudyPopCards = {
    IMG_ICON_SVG,
    setLang,
    t: ct,
    displayDeck,
    escHtml,
    mediaUrl,
    getKindMeta,
    renderRichText,
    renderCodeBlock,
    renderCardBody,
    openLightbox,
    copyText,
    setMediaRate,
    toggleVideoLoop
  };
})(window);

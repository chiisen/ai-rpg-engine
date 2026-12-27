// AI RPG Engine 網頁版的檔案工具（issue #74、#75）：讀拖進來的資料夾、zip、game.json，
// 轉成遊戲吃的「路徑 → 內容」；也能把專案打包成 zip 下載。檔案只在瀏覽器裡處理，不會送出去。
(function () {
  "use strict";

  var MAX_TOTAL = 60 * 1024 * 1024; // 拖進來的東西最多 60 MB，免得瀏覽器卡死

  // ───── CRC32 與 zip（只存不壓縮，所有瀏覽器都能做） ─────
  var CRC_TABLE = (function () {
    var t = new Uint32Array(256);
    for (var n = 0; n < 256; n++) {
      var c = n;
      for (var k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
      t[n] = c >>> 0;
    }
    return t;
  })();
  function crc32(bytes) {
    var c = 0xffffffff;
    for (var i = 0; i < bytes.length; i++) c = CRC_TABLE[(c ^ bytes[i]) & 0xff] ^ (c >>> 8);
    return (c ^ 0xffffffff) >>> 0;
  }

  // files：路徑 → 字串或 Uint8Array。回傳 Blob。
  function makeZip(files) {
    var enc = new TextEncoder();
    var parts = [], central = [], offset = 0;
    Object.keys(files).sort().forEach(function (path) {
      var v = files[path];
      var data = typeof v === "string" ? enc.encode(v) : v;
      var name = enc.encode(path);
      var crc = crc32(data);
      var head = new DataView(new ArrayBuffer(30));
      head.setUint32(0, 0x04034b50, true);
      head.setUint16(4, 20, true);
      head.setUint16(6, 0x0800, true); // 檔名用 UTF-8
      head.setUint16(8, 0, true); // 不壓縮
      head.setUint32(14, crc, true);
      head.setUint32(18, data.length, true);
      head.setUint32(22, data.length, true);
      head.setUint16(26, name.length, true);
      parts.push(head.buffer, name, data);
      var cd = new DataView(new ArrayBuffer(46));
      cd.setUint32(0, 0x02014b50, true);
      cd.setUint16(4, 20, true);
      cd.setUint16(6, 20, true);
      cd.setUint16(8, 0x0800, true);
      cd.setUint32(16, crc, true);
      cd.setUint32(20, data.length, true);
      cd.setUint32(24, data.length, true);
      cd.setUint16(28, name.length, true);
      cd.setUint32(42, offset, true);
      central.push(cd.buffer, name);
      offset += 30 + name.length + data.length;
    });
    var size = central.reduce(function (s, b) { return s + b.byteLength; }, 0);
    var end = new DataView(new ArrayBuffer(22));
    var count = Object.keys(files).length;
    end.setUint32(0, 0x06054b50, true);
    end.setUint16(8, count, true);
    end.setUint16(10, count, true);
    end.setUint32(12, size, true);
    end.setUint32(16, offset, true);
    return new Blob(parts.concat(central, [end.buffer]), { type: "application/zip" });
  }

  // 讀 zip：回傳 [{path, bytes}]。壓縮過的檔案用瀏覽器內建的 DecompressionStream 解開。
  async function readZip(buf) {
    var dv = new DataView(buf), u8 = new Uint8Array(buf);
    var eocd = -1;
    for (var i = buf.byteLength - 22; i >= Math.max(0, buf.byteLength - 65557); i--) {
      if (dv.getUint32(i, true) === 0x06054b50) { eocd = i; break; }
    }
    if (eocd < 0) throw new Error("不是 zip 檔");
    var n = dv.getUint16(eocd + 10, true), p = dv.getUint32(eocd + 16, true);
    var dec = new TextDecoder(), out = [];
    for (var k = 0; k < n; k++) {
      if (dv.getUint32(p, true) !== 0x02014b50) throw new Error("zip 目錄格式不對");
      var method = dv.getUint16(p + 10, true);
      var csize = dv.getUint32(p + 20, true);
      var nlen = dv.getUint16(p + 28, true), elen = dv.getUint16(p + 30, true), clen = dv.getUint16(p + 32, true);
      var local = dv.getUint32(p + 42, true);
      var path = dec.decode(u8.subarray(p + 46, p + 46 + nlen));
      p += 46 + nlen + elen + clen;
      if (path.endsWith("/")) continue;
      var start = local + 30 + dv.getUint16(local + 26, true) + dv.getUint16(local + 28, true);
      var raw = u8.subarray(start, start + csize);
      var bytes;
      if (method === 0) bytes = raw.slice();
      else if (method === 8) {
        if (typeof DecompressionStream === "undefined") throw new Error("這個瀏覽器不能解壓縮 zip，請改拖資料夾");
        var ds = new Blob([raw]).stream().pipeThrough(new DecompressionStream("deflate-raw"));
        bytes = new Uint8Array(await new Response(ds).arrayBuffer());
      } else throw new Error("不支援的 zip 壓縮方式：" + path);
      out.push({ path: path, bytes: bytes });
    }
    return out;
  }

  // 拖進來的東西（DataTransfer）→ [{path, bytes}]
  async function readDrop(dt) {
    var entries = [];
    var items = dt.items ? Array.prototype.slice.call(dt.items) : [];
    var roots = items.map(function (it) { return it.webkitGetAsEntry ? it.webkitGetAsEntry() : null; })
      .filter(function (e) { return e; });
    var total = 0;
    async function fileBytes(file, path) {
      total += file.size;
      if (total > MAX_TOTAL) throw new Error("檔案太大（超過 60 MB）");
      if (/\.zip$/i.test(path)) {
        var z = await readZip(await file.arrayBuffer());
        z.forEach(function (e) { entries.push(e); });
      } else {
        entries.push({ path: path, bytes: new Uint8Array(await file.arrayBuffer()) });
      }
    }
    async function walk(entry, prefix) {
      var path = prefix + entry.name;
      if (entry.isFile) {
        var file = await new Promise(function (ok, bad) { entry.file(ok, bad); });
        await fileBytes(file, path);
      } else if (entry.isDirectory) {
        if (entry.name.charAt(0) === ".") return;
        var reader = entry.createReader();
        for (;;) {
          var batch = await new Promise(function (ok, bad) { reader.readEntries(ok, bad); });
          if (!batch.length) break;
          for (var i = 0; i < batch.length; i++) await walk(batch[i], path + "/");
        }
      }
    }
    if (roots.length) {
      for (var i = 0; i < roots.length; i++) await walk(roots[i], "");
    } else {
      var files = Array.prototype.slice.call(dt.files || []);
      for (var j = 0; j < files.length; j++) await fileBytes(files[j], files[j].name);
    }
    return entries;
  }

  function b64(bytes) {
    var s = "";
    for (var i = 0; i < bytes.length; i += 0x8000) {
      s += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
    }
    return btoa(s);
  }

  // [{path, bytes}] → 遊戲的檔案集合（路徑 → 字串）。找不到專案就丟出錯誤。
  function toProjectFiles(entries) {
    var dec = new TextDecoder();
    // 匯出的 game.json：本身就是打包好的檔案集合
    var bundles = entries.filter(function (e) { return /(^|\/)game\.json$/.test(e.path); });
    var projects = entries.filter(function (e) { return /(^|\/)project\.json$/.test(e.path); })
      .sort(function (a, b) { return a.path.length - b.path.length; });
    var files = {};
    if (projects.length) {
      var root = projects[0].path.replace(/project\.json$/, "");
      // 專案根目錄：game_data 的上一層（assets 在那裡）
      var top = root.replace(/game_data\/$/, "");
      entries.forEach(function (e) {
        if (e.path.indexOf(root) === 0) {
          var rel = e.path.slice(root.length);
          if (/\.json$/.test(rel) || /^plugins\/[^/]+\.rhai$/.test(rel)) files[rel] = dec.decode(e.bytes);
        }
        var img = e.path.indexOf(top) === 0 && e.path.slice(top.length).match(/^(assets|images)\/(?:.*\/)?([^/]+)\.png$/i);
        if (img) files["images/" + img[2] + ".png"] = b64(e.bytes);
      });
    } else if (bundles.length) {
      var text = dec.decode(bundles[0].bytes);
      var parsed;
      try { parsed = JSON.parse(text); } catch (err) { throw new Error("game.json 不是正確的 JSON：" + err.message); }
      if (!parsed || typeof parsed !== "object" || !parsed["project.json"]) {
        throw new Error("game.json 裡沒有 project.json（要用 rpg-player 的 pack 或 export 產生）");
      }
      files = parsed;
      var top2 = bundles[0].path.replace(/game\.json$/, "");
      entries.forEach(function (e) {
        var m = e.path.indexOf(top2) === 0 && e.path.slice(top2.length).match(/^images\/(?:.*\/)?([^/]+)\.png$/i);
        if (m) files["images/" + m[1] + ".png"] = b64(e.bytes);
      });
    } else {
      throw new Error("找不到專案：請拖 game_data 資料夾（裡面有 project.json）、整個專案資料夾、zip，或匯出的 game.json");
    }
    return files;
  }

  // 錯誤位置（例如 maps/village_01.legend.C.chest）→ 檔案路徑與 JSON 裡的鍵
  function issueFile(path, files) {
    var names = Object.keys(files).filter(function (f) { return !/^images\//.test(f); })
      .sort(function (a, b) { return b.length - a.length; });
    for (var i = 0; i < names.length; i++) {
      var f = names[i], stem = f.replace(/\.(json|rhai)$/, "");
      if (path === f || path.indexOf(f + ".") === 0) return { file: f, keys: path.slice(f.length + 1) };
      if (path === stem || path.indexOf(stem + ".") === 0 || path.indexOf(stem + "[") === 0) {
        return { file: f, keys: path.slice(stem.length).replace(/^\./, "") };
      }
    }
    return null;
  }

  // 依鍵的順序在文字裡往下找，回傳大概的行號（從 1 開始）
  function issueLine(text, keys) {
    var parts = (keys || "").split(/[.\[\]]+/).filter(function (k) { return k && !/^\d+$/.test(k); });
    var pos = 0;
    parts.forEach(function (k) {
      var i = text.indexOf('"' + k + '"', pos);
      if (i >= 0) pos = i;
    });
    return text.slice(0, pos).split("\n").length;
  }

  window.RpgFiles = {
    makeZip: makeZip,
    readZip: readZip,
    readDrop: readDrop,
    toProjectFiles: toProjectFiles,
    issueFile: issueFile,
    issueLine: issueLine,
  };
})();

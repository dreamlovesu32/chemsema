import assert from "node:assert/strict";
import test from "node:test";
import { translate } from "../../viewer/interface_language.js";

test("scientific controls translate in both directions without changing units or arbitrary labels", () => {
  const labels = [
    ["Template Library Layout", "模板库布局"], ["Cell width", "单元格宽度"],
    ["The grid needs at least 44 cells.", "网格至少需要 44 个单元格。"],
    ["The smaller grid would remove a template. Rearrange templates first.", "缩小网格会丢失模板，请先调整模板位置。"],
    ["TLC Plate Properties", "薄层色谱板属性"],
    ["Gel Electrophoresis Properties", "凝胶电泳属性"],
    ["Lane 12", "泳道 12"], ["Spot 3", "斑点 3"], ["Band 4", "条带 4"],
    ["Remove spot", "移除斑点"], ["Add band", "添加条带"],
    ["Horizontal position (0–1)", "水平位置 (0–1)"],
    ["Opacity (0–1)", "不透明度 (0–1)"], ["Label size (pt)", "标签字号 (pt)"],
    ["X axis units", "X 轴单位"], ["Parts per million", "百万分率 (ppm)"],
    ["Y scale", "Y 轴缩放比例"], ["Arbitrary units", "任意单位"],
    ["Enter axis values with a nonzero X interval and Y scale.", "X 轴间隔和 Y 轴缩放比例均不能为零。"],
    ["Lane A", "Lane A"], ["Rf", "Rf"], ["shift ppm", "shift ppm"],
    ["Source: 96 × 64 px", "原图尺寸 96 × 64 px"], ["Full Image", "完整图片"],
  ];
  const previous = globalThis.document;
  try {
    for (const lang of ["en", "zh-CN", "en"]) {
      globalThis.document = { documentElement: { lang } };
      for (const [label, zh] of labels) assert.equal(translate(label), lang === "en" ? label : zh);
    }
  } finally {
    if (previous === undefined) delete globalThis.document;
    else globalThis.document = previous;
  }
});

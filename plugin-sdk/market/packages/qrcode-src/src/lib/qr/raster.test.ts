import { describe, expect, it } from "vitest";
import {
  base64ToBytes,
  svgToPngBase64,
  svgToPngBytes,
  type RasterDeps,
  type RasterImage,
} from "./raster";

/**
 * 栅格化测试（注入假 canvas / 假图片加载）。
 *
 * 生产路径是 `<img src="data:image/svg+xml;base64,…"> + decode() + drawImage`；
 * happy-dom 没有真实图片解码器，所以这里只验证「尺寸、铺底、绘制顺序、字节结果」
 * 这几件不依赖像素的事。
 */

interface Calls {
  size?: number;
  fillStyle?: string;
  fillRect?: number[];
  drawImage?: [unknown, number, number, number, number];
  closed?: boolean;
  dataUrl?: string;
}

function fakeDeps(): { deps: RasterDeps; calls: Calls; image: RasterImage } {
  const calls: Calls = {};
  const ctx = {
    fillStyle: "",
    fillRect(x: number, y: number, w: number, h: number) {
      calls.fillStyle = ctx.fillStyle;
      calls.fillRect = [x, y, w, h];
    },
    drawImage(image: unknown, x: number, y: number, w: number, h: number) {
      calls.drawImage = [image, x, y, w, h];
    },
  };
  const pngBlob = {
    arrayBuffer: async () => new Uint8Array([1, 2, 3, 4]).buffer,
  } as unknown as Blob;
  const canvas = {
    width: 0,
    height: 0,
    getContext: () => ctx,
    toBlob: (callback: (blob: Blob | null) => void) => callback(pngBlob),
  } as unknown as HTMLCanvasElement;
  const image: RasterImage = {
    width: 21,
    height: 21,
    close: () => {
      calls.closed = true;
    },
  };
  const deps: RasterDeps = {
    createCanvas: (size) => {
      calls.size = size;
      canvas.width = size;
      canvas.height = size;
      return canvas;
    },
    loadImage: async (dataUrl) => {
      calls.dataUrl = dataUrl;
      return image;
    },
  };
  return { deps, calls, image };
}

describe("svgToPngBytes", () => {
  it("先铺白底再绘制，返回 PNG 字节并释放图片", async () => {
    const { deps, calls, image } = fakeDeps();
    const bytes = await svgToPngBytes("<svg></svg>", 1024, "#FFFFFF", deps);

    expect(Array.from(bytes)).toEqual([1, 2, 3, 4]);
    expect(calls.size).toBe(1024);
    expect(calls.fillRect).toEqual([0, 0, 1024, 1024]);
    expect(calls.fillStyle).toBe("#FFFFFF");
    expect(calls.drawImage?.[0]).toBe(image);
    expect(calls.drawImage?.slice(1)).toEqual([0, 0, 1024, 1024]);
    expect(calls.closed).toBe(true);
    expect(calls.dataUrl?.startsWith("data:image/svg+xml;base64,")).toBe(true);
  });

  it("自定义背景色生效", async () => {
    const { deps, calls } = fakeDeps();
    await svgToPngBytes("<svg></svg>", 512, "#101010", deps);
    expect(calls.fillStyle).toBe("#101010");
  });

  it("尺寸收敛：过小 → 128，过大 → 4096", async () => {
    const small = fakeDeps();
    await svgToPngBytes("<svg></svg>", 10, "#FFFFFF", small.deps);
    expect(small.calls.size).toBe(128);

    const large = fakeDeps();
    await svgToPngBytes("<svg></svg>", 100_000, "#FFFFFF", large.deps);
    expect(large.calls.size).toBe(4096);
  });

  it("图片加载失败时向上抛错（不产生半张图）", async () => {
    const canvas = {
      width: 0,
      height: 0,
      getContext: () => ({ fillStyle: "", fillRect() {}, drawImage() {} }),
      toBlob: (callback: (blob: Blob | null) => void) => callback(null),
    } as unknown as HTMLCanvasElement;
    const deps: RasterDeps = {
      createCanvas: () => canvas,
      loadImage: async () => {
        throw new Error("SVG 解码失败");
      },
    };
    await expect(svgToPngBytes("<svg></svg>", 512, "#FFFFFF", deps)).rejects.toThrow(
      "SVG 解码失败",
    );
  });

  it("Base64 输出与字节一致", async () => {
    const { deps } = fakeDeps();
    const base64 = await svgToPngBase64("<svg></svg>", 1024, "#FFFFFF", deps);
    expect(base64).toBe("AQIDBA==");
  });
});

describe("字节工具", () => {
  it("Base64 还原字节", () => {
    expect(Array.from(base64ToBytes("AQIDBA=="))).toEqual([1, 2, 3, 4]);
  });
});

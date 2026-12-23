# Paints pictures with much detail, for looking at thumbnails and measuring them: a page with small
# text and fine lines, and something like a landscape.
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing.Common, System.Drawing.Primitives, System.Private.Windows.Core, System.Private.Windows.GdiPlus -IgnoreWarnings -WarningAction Ignore -TypeDefinition '
using System; using System.Drawing; using System.Drawing.Imaging;
public static class Scenes {
  public static void Page(string file, ImageFormat f, int w, int h) {
    var b = new Bitmap(w, h, PixelFormat.Format24bppRgb); var g = Graphics.FromImage(b);
    g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.AntiAlias;
    g.Clear(Color.White); g.FillRectangle(Brushes.MidnightBlue, 0, 0, w, h / 14); g.FillRectangle(Brushes.WhiteSmoke, 0, h / 14, w / 5, h);
    float u = h / 1080f;
    using (var big = new Font("Segoe UI", 44 * u, GraphicsUnit.Pixel)) using (var mid = new Font("Segoe UI", 28 * u, GraphicsUnit.Pixel)) using (var small = new Font("Segoe UI", 16 * u, GraphicsUnit.Pixel)) {
      g.DrawString("Quarterly report 2026", big, Brushes.White, 30 * u, 10 * u);
      for (int i = 0; i < 14; i++) g.DrawString("Menu item " + i, mid, Brushes.Black, 30 * u, (110 + i * 64) * u);
      g.DrawString("The kitchen renovation", big, Brushes.Black, w / 5f + 40 * u, 100 * u);
      for (int i = 0; i < 24; i++) g.DrawString("Line " + i + " of the story about the sea and the wind, with small words", i < 10 ? mid : small, i % 5 == 4 ? Brushes.Firebrick : Brushes.Black, w / 5f + 40 * u, (170 + (i < 10 ? i * 40 : 400 + (i - 10) * 26)) * u);
    }
    for (int i = 0; i < 40; i++) g.DrawLine(new Pen(Color.Black, 1 + 2 * u), w * 0.7f + i * w * 0.007f, h * 0.15f, w * 0.7f + i * w * 0.007f, h * 0.35f);
    for (int i = 0; i < 16; i++) g.DrawLine(new Pen(Color.Teal, 3 * u), w * 0.7f, h * 0.9f, w * 0.7f + i * w * 0.018f, h * 0.45f);
    g.DrawEllipse(new Pen(Color.OrangeRed, 5 * u), w * 0.75f, h * 0.55f, h * 0.3f, h * 0.3f);
    b.Save(file, f); b.Dispose();
  }
  // Something like a landscape: sky, hills with rough edges, and grass.
  public static void Nature(string file, ImageFormat f, int w, int h) {
    var b = new Bitmap(w, h, PixelFormat.Format24bppRgb); var d = b.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.WriteOnly, b.PixelFormat);
    var row = new byte[d.Stride]; var hill = new double[4, w]; var r = new Random(5);
    for (int k = 0; k < 4; k++) for (int o = 1; o < 400; o = o * 3 / 2 + 1) { double p = r.NextDouble() * 6, a = 0.12 / o; for (int x = 0; x < w; x++) hill[k, x] += a * Math.Sin(p + x * 6.283 * o / w); }
    var n = new double[256, 256]; for (int i = 0; i < 65536; i++) n[i / 256, i % 256] = r.NextDouble();
    for (int y = 0; y < h; y++) { for (int x = 0; x < w; x++) {
      double t = (double)y / h, R = 110 + 110 * t, G = 160 + 60 * t, B = 230;
      for (int k = 0; k < 4; k++) if (t > 0.35 + 0.15 * k + hill[k, x]) { double v = 0; for (int s = 1; s < 200; s *= 3) v += n[(y / s) & 255, (x * 3 / (s * 2)) & 255]; v = 0.5 + v / 5; R = (90 - 12 * k) * v * 1.2; G = (120 + 8 * k) * v; B = (110 - 26 * k) * v; }
      row[x * 3] = (byte)Math.Min(255, B); row[x * 3 + 1] = (byte)Math.Min(255, G); row[x * 3 + 2] = (byte)Math.Min(255, R); }
      System.Runtime.InteropServices.Marshal.Copy(row, 0, d.Scan0 + y * d.Stride, d.Stride); }
    b.UnlockBits(d); b.Save(file, f); b.Dispose();
  }
}'

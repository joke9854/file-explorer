// For `compare.ps1`.
using System;
using System.Runtime.InteropServices;

/// Looks at a part of the screen.
public static class Screen
{
    /// How many points of it have this colour or nearly so, looking at every third one.
    public static int Count(int x, int y, int width, int height, int red, int green, int blue)
    {
        using (var picture = new System.Drawing.Bitmap(width, height, System.Drawing.Imaging.PixelFormat.Format32bppRgb))
        {
            using (var g = System.Drawing.Graphics.FromImage(picture)) g.CopyFromScreen(x, y, 0, 0, picture.Size);
            var all = picture.LockBits(new System.Drawing.Rectangle(0, 0, width, height), System.Drawing.Imaging.ImageLockMode.ReadOnly, picture.PixelFormat);
            var points = new byte[all.Stride * height];
            Marshal.Copy(all.Scan0, points, 0, points.Length);
            int found = 0;
            for (int j = 0; j < height; j += 3)
                for (int i = 0; i < width; i += 3)
                {
                    int at = j * all.Stride + i * 4;
                    if (Math.Abs(points[at] - blue) < 14 && Math.Abs(points[at + 1] - green) < 14 && Math.Abs(points[at + 2] - red) < 14) found++;
                }
            picture.UnlockBits(all);
            return found;
        }
    }
}

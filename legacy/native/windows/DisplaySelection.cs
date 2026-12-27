using System.Drawing;

internal readonly record struct PhysicalSize(int WidthCm,int HeightCm) {
    internal bool IsValid => WidthCm is >0 and <=255 && HeightCm is >0 and <=255;
    internal long DiagonalSquared => (long)WidthCm*WidthCm+(long)HeightCm*HeightCm;
}

internal sealed record DisplayCandidate(string DeviceName,Rectangle Bounds,bool Primary,PhysicalSize? Physical);

internal static class DisplaySelection {
    internal static DisplayCandidate Largest(IEnumerable<DisplayCandidate> displays) {
        var usable=displays.Where(d=>d.Bounds.Width>0&&d.Bounds.Height>0).ToArray();
        if(usable.Length==0)throw new ArgumentException("No usable display");
        bool physical=usable.All(d=>d.Physical is { IsValid:true });
        return usable.OrderByDescending(d=>physical?d.Physical!.Value.DiagonalSquared:(long)d.Bounds.Width*d.Bounds.Height)
            .ThenByDescending(d=>d.Primary)
            .ThenBy(d=>d.DeviceName,StringComparer.OrdinalIgnoreCase)
            .First();
    }

    internal static HashSet<string> UniqueInterfaces(IEnumerable<string?> interfaces) =>
        interfaces.OfType<string>().GroupBy(s=>s,StringComparer.OrdinalIgnoreCase)
            .Where(g=>g.Count()==1).Select(g=>g.Key).ToHashSet(StringComparer.OrdinalIgnoreCase);

    // EDID base-block dimensions are centimeters; zero in either field can encode an aspect ratio.
    internal static PhysicalSize? ReadEdid(byte[]? data) {
        if(data is null||data.Length<128||!data.AsSpan(0,8).SequenceEqual(new byte[]{0,255,255,255,255,255,255,0})||data[18]!=1)return null;
        int checksum=0;
        for(int i=0;i<128;i++)checksum+=data[i];
        if((checksum&255)!=0)return null;
        var size=new PhysicalSize(data[21],data[22]);
        return size.IsValid?size:null;
    }
}

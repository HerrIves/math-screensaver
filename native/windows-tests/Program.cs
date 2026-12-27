using System.Drawing;

static void Check(bool success,string test) {
    if(!success)throw new Exception(test);
    Console.WriteLine("PASS: "+test);
}
var laptop=new DisplayCandidate("laptop",new Rectangle(0,0,3840,2160),true,new PhysicalSize(31,17));
var larger=new DisplayCandidate("larger",new Rectangle(-1920,-120,1920,1080),false,new PhysicalSize(61,35));
Check(DisplaySelection.Largest(new[]{laptop,larger})==larger,"larger physical diagonal wins over higher resolution");
Check(DisplaySelection.Largest(new[]{laptop,larger}).Bounds==new Rectangle(-1920,-120,1920,1080),"preserve negative X and Y origins");
Check(DisplaySelection.Largest(new[]{laptop,larger with {Physical=null}})==laptop,"one missing EDID means resolution fallback for all");
Check(DisplaySelection.Largest(new[]{laptop,larger with {Physical=new PhysicalSize(0,35)}})==laptop,"invalid EDID dimensions force fallback");
Check(DisplaySelection.Largest(new[]{larger,laptop with {Physical=larger.Physical}}).DeviceName=="laptop","equal physical diagonal prefers primary");
Check(DisplaySelection.Largest(new[]{larger with {Physical=null},laptop with {Physical=null,Bounds=new Rectangle(0,0,1920,1080)}}).Primary,"equal fallback resolution prefers primary");
Check(DisplaySelection.Largest(new[]{larger})==larger,"single monitor");
Check(DisplaySelection.Largest(new[]{larger,laptop with {Bounds=Rectangle.Empty}})==larger,"ignore unusable display bounds");
try{DisplaySelection.Largest(Array.Empty<DisplayCandidate>());throw new Exception("No display accepted");}catch(ArgumentException){Console.WriteLine("PASS: no usable display fails safely");}
Check(DisplaySelection.UniqueInterfaces(new string?[]{"monitorA","MONITORA","monitorB",null}).SetEquals(new[]{"monitorB"}),"ambiguous repeated monitor identities excluded from EDID lookup");
var edid=new byte[128];
new byte[]{0,255,255,255,255,255,255,0}.CopyTo(edid,0);
edid[18]=1;edid[19]=4;edid[21]=61;edid[22]=35;
void Checksum(){edid[127]=0;edid[127]=(byte)(256-edid.Sum(x=>(int)x)%256);}
Checksum();
Check(DisplaySelection.ReadEdid(edid)==new PhysicalSize(61,35),"valid EDID physical centimeters");
edid[22]=0;Checksum();
Check(DisplaySelection.ReadEdid(edid)==null,"EDID aspect-ratio-only value is not a size");
edid[22]=35;Checksum();edid[10]++;
Check(DisplaySelection.ReadEdid(edid)==null,"invalid EDID checksum");
Check(DisplaySelection.ReadEdid(new byte[127])==null,"truncated EDID");
Console.WriteLine("All monitor-selection tests passed.");

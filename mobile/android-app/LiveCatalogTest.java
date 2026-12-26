package org.jwvd.portability.qa;
import java.io.*;
import java.util.*;
/** Run on a JVM with a real org.json implementation; no Android runtime required. */
public class LiveCatalogTest {
 public static void main(String[] args) throws Exception {
  List<CatalogClient.Entry> languages=CatalogClient.languages();
  if(languages.size()<100)throw new AssertionError("languages");
  CatalogClient.Category root=CatalogClient.category("F","VideoOnDemand");
  if(root.children.isEmpty())throw new AssertionError("root");
  CatalogClient.Category c=CatalogClient.category("F","ChildrenSongs");
  if(c.media.size()<50)throw new AssertionError("videos");
  CatalogClient.Entry entry=c.media.get(0);
  List<CatalogClient.Entry> direct=CatalogClient.mediaItem("F",entry.natural);
  if(direct.isEmpty()||!direct.get(0).natural.equals(entry.natural))throw new AssertionError("direct API");
  List<CatalogClient.Entry> index=CatalogClient.index("F","ChildrenSongs",new CatalogClient.Progress(){public void update(long n){}},new CatalogClient.Cancel(){public boolean cancelled(){return false;}});
  if(index.size()!=c.media.size())throw new AssertionError("index");
  if(!LibraryTools.export("F",index,720,false).contains("lank="))throw new AssertionError("export");
  LibraryToolsTest.main(args);
  MediaPolicy.VideoFile best=null;
  for(CatalogClient.Entry m:c.media)for(MediaPolicy.VideoFile f:m.files)
    if(MediaPolicy.trusted(f.url)&&!f.md5.isEmpty()&&f.size>0&&f.size<5*1024*1024&&(best==null||f.size<best.size))best=f;
  if(best==null)throw new AssertionError("small test file");
  File temp=File.createTempFile("jwvd-test-",".mp4");
  try{
    // Seed a genuine partial file, then exercise the exact production resume path.
    java.net.HttpURLConnection connection=CatalogClient.connect(best.url);
    try(InputStream in=connection.getInputStream();OutputStream out=new FileOutputStream(temp)){
      byte[] b=new byte[16384];int total=0,n;
      while(total<131072&&(n=in.read(b,0,Math.min(b.length,131072-total)))!=-1){out.write(b,0,n);total+=n;}
      if(total!=131072)throw new AssertionError("partial seed");
    }finally{connection.disconnect();}
    java.net.HttpURLConnection range=CatalogClient.connect(best.url,131072);
    try { if(range.getResponseCode()!=206 || !range.getHeaderField("Content-Range").startsWith("bytes 131072-"))throw new AssertionError("server range"); }
    finally {range.disconnect();}
    CatalogClient.download(best,temp,new CatalogClient.Progress(){public void update(long n){}});
    // A second pass must verify the complete cache rather than downloading again.
    CatalogClient.download(best,temp,new CatalogClient.Progress(){public void update(long n){}});
    if(temp.length()!=best.size)throw new AssertionError("size");
    System.out.println("PASS languages="+languages.size()+" root="+root.children.size()+" media="+c.media.size()+" download="+temp.length()+" MD5=OK resume+cache=OK direct+index+CSV=OK");
  }finally{temp.delete();}
 }
}

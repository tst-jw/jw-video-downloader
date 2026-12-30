package org.jwvd.portability.qa;
import java.util.*;
public class MetadataOnlyTest {
 public static void main(String[] args)throws Exception{
  List<CatalogClient.Entry> languages=CatalogClient.languages();
  CatalogClient.Category root=CatalogClient.category("F","VideoOnDemand");
  if(languages.size()<100||root.children.isEmpty())throw new AssertionError("metadata");
  CatalogClient.Category selected=null;
  Deque<CatalogClient.Entry> queue=new ArrayDeque<>(root.children);Set<String> seen=new HashSet<>();
  while(!queue.isEmpty()&&seen.size()<40){CatalogClient.Entry child=queue.removeFirst();if(!seen.add(child.key))continue;
   String k=child.key.toLowerCase(Locale.ROOT);
   if(k.contains("song")||k.contains("music")||k.contains("children"))continue;
   CatalogClient.Category candidate=CatalogClient.category("F",child.key);
   if(!candidate.media.isEmpty()){selected=candidate;break;}queue.addAll(candidate.children);
  }
  if(selected==null)throw new AssertionError("metadata category not found");
  CatalogClient.Entry entry=selected.media.get(0);
  if(entry.natural.isEmpty()||CatalogClient.mediaItem("F",entry.natural).isEmpty())throw new AssertionError("metadata direct link");
  if(!LibraryTools.export("F",selected.media,720,false).contains("lank="))throw new AssertionError("metadata CSV");
  System.out.println("PASS live metadata only: languages="+languages.size()+" root="+root.children.size()+" category-media="+selected.media.size()+" direct-link and CSV; no audio/video bytes fetched");
 }
}

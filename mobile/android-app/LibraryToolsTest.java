package org.jwvd.portability.qa;
import java.util.*;
public class LibraryToolsTest {
 public static void main(String[] args) throws Exception {
  if(!LibraryTools.matches("Jéhovah nous aide","jehov* aide")||LibraryTools.matches("Je vois Jéhovah","inconnu"))throw new AssertionError("search");
  LibraryTools.Link link=LibraryTools.parse("https://www.jw.org/finder?wtlocale=F&lank=pub-pkon_35_VIDEO","E");
  if(!link.lang.equals("F")||!link.key.equals("pub-pkon_35_VIDEO")||link.category)throw new AssertionError("link");
  LibraryTools.Link cat=LibraryTools.parse("https://www.jw.org/fr/bibliotheque/videos/#fr/categories/ChildrenSongs","F");
  if(!cat.category||!cat.key.equals("ChildrenSongs"))throw new AssertionError("category link");
  try{LibraryTools.parse("https://jw.org.bad/finder?lank=test","F");throw new AssertionError("unsafe link");}catch(IllegalArgumentException expected){}
  if(!LibraryTools.protectedFolder("primary%3AJW%20Library")||LibraryTools.protectedFolder("Download/JW Video Downloader DEV"))throw new AssertionError("folder protection");
  if(!LibraryTools.csv("=5+5").equals("\"'=5+5\""))throw new AssertionError("CSV formula");
  CatalogClient.Entry e=new CatalogClient.Entry("k","Titre",Arrays.asList(new MediaPolicy.VideoFile("720p","https://www.jw.org/test.mp4","md5","",100,false)),"pub-pkon_35_VIDEO","2026-01-05","2026-03-24");
  String csv=LibraryTools.export("F",Arrays.asList(e),720,false);
  if(!csv.contains("lank=pub-pkon_35_VIDEO")||!csv.contains("2026-03-24"))throw new AssertionError("CSV metadata");
  Map<String,List<LibraryTools.Match>> files=LibraryTools.fileIndex(Arrays.asList(e));
  if(LibraryTools.identify(files,"TEST.mp4",100)==null||LibraryTools.identify(files,"test.mp4",101)!=null||LibraryTools.identify(files,"other.mp4",100)!=null)throw new AssertionError("file recognition");
  if(LibraryTools.identify(files,"Titre (test).mp4",100)==null||LibraryTools.identify(files,"Titre (test).mp4",101)!=null||LibraryTools.identify(files,"Titre (other).mp4",100)!=null)throw new AssertionError("renamed file recognition");
  LibraryTools.Match m=LibraryTools.identify(files,"TEST.mp4",100);
  if(!LibraryTools.organizedName(m).equals("Titre-720p.mp4")||!LibraryTools.organizedCategory(m.entry).equals("Autres vidéos"))throw new AssertionError("organization naming");
  CatalogClient.Entry nested=new CatalogClient.Entry(e,Arrays.asList("Bible","Enfants"));LibraryTools.Match nm=new LibraryTools.Match(nested,m.file);
  if(!LibraryTools.organizedFolders(nested,0,"","F").equals(Arrays.asList("Bible, Enfants"))||!LibraryTools.organizedFolders(nested,1,"","F").equals(Arrays.asList("Bible","Enfants"))||!LibraryTools.organizedFolders(nested,2,"","F").equals(Arrays.asList("Bible"))||!LibraryTools.organizedFolders(nested,3,"","F").isEmpty()||!LibraryTools.organizedFolders(nested,4,"{Catégorie}/{Année}","F").equals(Arrays.asList("Bible","2026")))throw new AssertionError("five layouts");
  if(!LibraryTools.organizedName(nm,false).equals("Titre (test).mp4")||!LibraryTools.organizedName(nm,true).equals("test.mp4"))throw new AssertionError("original filename");
  if(!LibraryTools.organizedFolders(nested,4,"../{Langue}","F").equals(Arrays.asList("video","F")))throw new AssertionError("path traversal");
  System.out.println("PASS: five layouts, original name, traversal guard");
  Set<String> existing=new HashSet<>(Arrays.asList("clip.vtt","démo.srt"));
  if(!SubtitleBatch.exists(existing,"Clip.srt")||!SubtitleBatch.exists(existing,"Démo.srt")||SubtitleBatch.exists(existing,"Other.srt")||SubtitleBatch.safeSubtitleName("../x.srt")||!SubtitleBatch.safeSubtitleName("Titre QA.srt"))throw new AssertionError("subtitle missing/guard");
  if(!SubtitleBatch.inPeriod("2026-12-20","", "2026-12-17",1)||SubtitleBatch.inPeriod("2026-12-20","", "2026-12-17",2)||!SubtitleBatch.inPeriod("2025-01-01","2026-12-20","2026-12-17",2))throw new AssertionError("news date filter");
  System.out.println("PASS: subtitle missing/duplicate guards and news periods");
  System.out.println("PASS: file recognition, search, video link, category link, URL rejection, folder guard, CSV formula, CSV metadata");
 }
}

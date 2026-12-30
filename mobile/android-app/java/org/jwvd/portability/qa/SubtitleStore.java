package org.jwvd.portability.qa;
import android.content.ContentResolver;
import android.database.Cursor;
import android.net.Uri;
import android.provider.DocumentsContract;
import java.io.*;
import java.util.*;
import java.nio.charset.StandardCharsets;
final class SubtitleStore {
 interface Fetcher{byte[] fetch(String url)throws Exception;}
 static final class Result{int saved,skipped,failed;}
 static Result download(ContentResolver resolver,Uri tree,List<SubtitleBatch.Item> queue,Fetcher fetcher,CatalogClient.Cancel cancel)throws Exception{
  return downloadInto(resolver,DocumentsContract.buildDocumentUriUsingTree(tree,DocumentsContract.getTreeDocumentId(tree)),queue,fetcher,cancel);
 }
 static Result downloadInto(ContentResolver resolver,Uri tree,List<SubtitleBatch.Item> queue,Fetcher fetcher,CatalogClient.Cancel cancel)throws Exception{
  String id=DocumentsContract.getDocumentId(tree);
  if(LibraryTools.protectedFolder(id)||LibraryTools.protectedFolder(tree.toString()))throw new IOException("Dossier JW Library refusé");
  Uri base=DocumentsContract.buildDocumentUriUsingTree(tree,id),children=DocumentsContract.buildChildDocumentsUriUsingTree(tree,id);
  Set<String> names=new HashSet<>();
  try(Cursor c=resolver.query(children,new String[]{DocumentsContract.Document.COLUMN_DISPLAY_NAME},null,null,null)){if(c==null)throw new IOException("Dossier inaccessible");while(c.moveToNext()){String name=c.getString(0);if(name!=null)names.add(SubtitleBatch.normalizedName(name));if(names.size()>50000)throw new IOException("Dossier trop volumineux");}}
  Result result=new Result();
  for(SubtitleBatch.Item item:queue){
   if(cancel.cancelled())break;
   if(!SubtitleBatch.safeSubtitleName(item.name)||!MediaPolicy.trusted(item.url)){result.failed++;continue;}
   if(SubtitleBatch.exists(names,item.name)){result.skipped++;continue;}
   Uri dest=null;
   try{
    byte[] vtt=fetcher.fetch(item.url);if(cancel.cancelled())break;
    if(vtt.length>16*1024*1024)throw new IOException("Sous-titres trop volumineux");
    String raw=new String(vtt,StandardCharsets.UTF_8);if(!raw.replace("\uFEFF","").startsWith("WEBVTT"))throw new IOException("WebVTT invalide");
    byte[] srt=NativeCore.vttToSrt(vtt);if(srt.length==0||!new String(srt,StandardCharsets.UTF_8).contains("-->"))throw new IOException("SRT vide");
    dest=DocumentsContract.createDocument(resolver,base,"application/x-subrip",item.name);if(dest==null)throw new IOException("Création refusée");
    try(OutputStream out=resolver.openOutputStream(dest,"w")){if(out==null)throw new IOException("Écriture refusée");out.write(srt);}
    if(cancel.cancelled())throw new InterruptedIOException("Arrêt");
    try(InputStream in=resolver.openInputStream(dest)){if(in==null)throw new IOException("Relecture impossible");BufferedInputStream buffered=new BufferedInputStream(in);for(byte b:srt)if(buffered.read()!=(b&255))throw new IOException("Copie SRT non conforme");if(buffered.read()!=-1)throw new IOException("Taille SRT non conforme");}
    names.add(SubtitleBatch.normalizedName(item.name));result.saved++;
   }catch(Exception e){if(dest!=null)try{DocumentsContract.deleteDocument(resolver,dest);}catch(Exception ignored){}if(cancel.cancelled())break;result.failed++;}
  }
  return result;
 }
}

package org.jwvd.portability.qa;
import android.content.*;
import android.database.Cursor;
import android.net.Uri;
import android.provider.DocumentsContract;
import java.io.*;
import java.util.*;
import org.json.*;
/** Only files created and verified by this DEV application are registered. No permanent deletion. */
final class ManagedFiles {
 static final String KEY="managedVideosV1", AUTH="com.android.externalstorage.documents";
 static final CatalogClient.Cancel NEVER=new CatalogClient.Cancel(){public boolean cancelled(){return false;}};
 static JSONArray read(SharedPreferences p){
  try{return new JSONArray(p.getString(KEY,"[]"));}catch(Exception e){return new JSONArray();}
 }
 static void write(SharedPreferences p,JSONArray items)throws IOException{
  if(!p.edit().putString(KEY,items.toString()).commit())throw new IOException("Registre non enregistré");
 }
 static boolean inDev(Uri root,Uri doc){
  try{
   if(!RootAccess.safe(root)||!AUTH.equals(root.getAuthority())||!AUTH.equals(doc.getAuthority())||LibraryTools.protectedFolder(doc.toString()))return false;
   String base=DocumentsContract.getTreeDocumentId(root),id=DocumentsContract.getDocumentId(doc);
   String prefix=base+(base.endsWith(":")||base.endsWith("/")?"":"/")+"JW Video Downloader DEV";
   return DocumentsContract.getTreeDocumentId(doc).equals(base)&&(id.equals(prefix)||id.startsWith(prefix+"/"));
  }catch(Exception e){return false;}
 }
 static void register(ContentResolver r,SharedPreferences p,Uri root,Uri parent,Uri file,String name,long size,String hash)throws Exception{
  if(!inDev(root,parent)||!inDev(root,file)||!hash.matches("[a-f0-9]{64}")||!name.toLowerCase(Locale.ROOT).endsWith(".mp4"))return;
  DestinationStore.Child current=DestinationStore.find(r,parent,name);
  if(current==null||!file.equals(current.uri))return;
  JSONArray items=read(p);if(items.length()>=3000)return;
  for(int i=0;i<items.length();i++)if(file.toString().equals(items.getJSONObject(i).optString("uri")))return;
  JSONObject o=new JSONObject();o.put("id",UUID.randomUUID().toString()).put("root",root.toString()).put("parent",parent.toString()).put("uri",file.toString()).put("name",name).put("size",size).put("sha256",hash).put("trashed",false);
  items.put(o);write(p,items);
 }
 static JSONObject find(JSONArray items,String id)throws Exception{
  for(int i=0;i<items.length();i++){JSONObject o=items.getJSONObject(i);if(id.equals(o.optString("id")))return o;}
  throw new IOException("Fichier non enregistré");
 }
 static Uri child(ContentResolver r,Uri parent,String name)throws Exception{
  DestinationStore.Child x=DestinationStore.find(r,parent,name);return x==null?null:x.uri;
 }
 static void checkHash(ContentResolver r,Uri file,String hash)throws Exception{
  if(file==null||!hash.equals(DestinationStore.digest(r.openInputStream(file),"SHA-256",NEVER)))throw new IOException("Fichier absent ou modifié : aucune action");
 }
 static void finishPending(ContentResolver r,SharedPreferences p,JSONArray all,JSONObject o)throws Exception{
  if(!o.has("pendingParent"))return;
  Uri from=Uri.parse(o.getString("currentParent")),to=Uri.parse(o.getString("pendingParent"));String name=o.getString("name");
  Uri old=child(r,from,name),next=child(r,to,name);
  if(old!=null&&next==null){checkHash(r,old,o.getString("sha256"));o.remove("pendingParent");o.remove("pendingTrash");write(p,all);return;}
  if(old==null&&next!=null){checkHash(r,next,o.getString("sha256"));o.put("uri",next.toString()).put("currentParent",to.toString()).put("trashed",o.getBoolean("pendingTrash"));o.remove("pendingParent");o.remove("pendingTrash");write(p,all);return;}
  throw new IOException("État ambigu : fichiers conservés, intervention manuelle requise");
 }
 static Uri verifiedUri(ContentResolver r,SharedPreferences p,String id)throws Exception{
  JSONObject o=find(read(p),id);
  if(o.optBoolean("trashed")||o.has("pendingParent"))throw new IOException("Vidéo non disponible");
  Uri root=Uri.parse(o.getString("root")),parent=Uri.parse(o.optString("currentParent",o.getString("parent"))),file=Uri.parse(o.getString("uri"));
  if(!RootAccess.accessible(r,root)||!inDev(root,parent)||!inDev(root,file)||!file.equals(child(r,parent,o.getString("name"))))throw new IOException("Fichier hors registre ou déplacé");
  checkHash(r,file,o.getString("sha256"));return file;
 }
 static Intent mediaIntent(Uri file,boolean share){
  if(!"content".equals(file.getScheme()))throw new IllegalArgumentException("URI de document requise");
  Intent i=share?new Intent(Intent.ACTION_SEND).setType("video/mp4").putExtra(Intent.EXTRA_STREAM,file):new Intent(Intent.ACTION_VIEW).setDataAndType(file,"video/mp4");
  i.setClipData(ClipData.newRawUri("Vidéo vérifiée",file));
  i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);return i;
 }
 static void move(ContentResolver r,SharedPreferences p,String id,boolean toTrash)throws Exception{
  JSONArray all=read(p);JSONObject o=find(all,id);Uri root=Uri.parse(o.getString("root")),parent=Uri.parse(o.getString("parent"));
  if(!RootAccess.accessible(r,root)||!inDev(root,parent))throw new IOException("Dossier d’origine non accessible");
  if(!o.has("currentParent"))o.put("currentParent",parent.toString());
  finishPending(r,p,all,o);
  if(o.getBoolean("trashed")==toTrash)return;
  Uri current=Uri.parse(o.getString("currentParent")),file=Uri.parse(o.getString("uri"));
  if(!inDev(root,current)||!inDev(root,file)||!file.equals(child(r,current,o.getString("name"))))throw new IOException("Fichier hors registre ou déplacé");
  checkHash(r,file,o.getString("sha256"));
  Uri target=parent;
  if(toTrash){Uri base=DocumentsContract.buildDocumentUriUsingTree(root,DocumentsContract.getTreeDocumentId(root));Uri dev=DestinationStore.folder(r,base,"JW Video Downloader DEV");Uri trash=DestinationStore.folder(r,dev,"_Corbeille JWVD");target=DestinationStore.folder(r,trash,o.getString("id"));}
  if(!inDev(root,target)||child(r,target,o.getString("name"))!=null)throw new IOException("Destination occupée : aucun écrasement");
  try(Cursor c=r.query(file,new String[]{DocumentsContract.Document.COLUMN_FLAGS},null,null,null)){if(c==null||!c.moveToFirst()||(c.getInt(0)&DocumentsContract.Document.FLAG_SUPPORTS_MOVE)==0)throw new IOException("Déplacement réversible non pris en charge par ce fournisseur");}
  o.put("pendingParent",target.toString()).put("pendingTrash",toTrash);write(p,all);
  Uri moved=DocumentsContract.moveDocument(r,file,current,target);
  if(moved==null)throw new IOException("Déplacement non confirmé, registre conservé");
  finishPending(r,p,all,o);
  if(o.getBoolean("trashed")!=toTrash)throw new IOException("Déplacement non confirmé");
 }
}

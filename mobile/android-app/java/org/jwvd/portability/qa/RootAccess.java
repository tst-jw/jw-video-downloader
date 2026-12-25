package org.jwvd.portability.qa;
import android.content.*;
import android.database.Cursor;
import android.net.Uri;
import android.provider.DocumentsContract;
import java.io.IOException;
final class RootAccess {
 static final int FLAGS=Intent.FLAG_GRANT_READ_URI_PERMISSION|Intent.FLAG_GRANT_WRITE_URI_PERMISSION;
 static boolean safe(Uri tree){
  try{return tree!=null&&"content".equals(tree.getScheme())&&DocumentsContract.isTreeUri(tree)&&!LibraryTools.protectedFolder(tree.toString())&&!LibraryTools.protectedFolder(DocumentsContract.getTreeDocumentId(tree));}
  catch(Exception e){return false;}
 }
 static boolean accessible(ContentResolver resolver,Uri tree){
  if(!safe(tree))return false;
  boolean granted=false;
  for(UriPermission p:resolver.getPersistedUriPermissions())if(tree.equals(p.getUri())&&p.isReadPermission()&&p.isWritePermission()){granted=true;break;}
  if(!granted)return false;
  try(Cursor c=resolver.query(DocumentsContract.buildDocumentUriUsingTree(tree,DocumentsContract.getTreeDocumentId(tree)),new String[]{DocumentsContract.Document.COLUMN_MIME_TYPE,DocumentsContract.Document.COLUMN_FLAGS},null,null,null)){
   return c!=null&&c.moveToFirst()&&DocumentsContract.Document.MIME_TYPE_DIR.equals(c.getString(0))&&(c.getInt(1)&DocumentsContract.Document.FLAG_DIR_SUPPORTS_CREATE)!=0;
  }catch(Exception e){return false;}
 }
 static Uri load(ContentResolver resolver,SharedPreferences p){
  String old=p.getString("rootUri","");if(old.isEmpty())return null;
  Uri uri=Uri.parse(old);return accessible(resolver,uri)?uri:null;
 }
 static void remember(ContentResolver resolver,SharedPreferences p,Uri tree,int granted)throws IOException{
  if(!safe(tree)||(granted&FLAGS)!=FLAGS)throw new IOException("Dossier protégé ou autorisation lecture/écriture absente");
  try{resolver.takePersistableUriPermission(tree,FLAGS);}catch(SecurityException ex){throw new IOException("Autorisation permanente refusée",ex);}
  if(!accessible(resolver,tree))throw new IOException("Dossier non accessible en écriture");
  p.edit().putString("rootUri",tree.toString()).apply();
 }
}
